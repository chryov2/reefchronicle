"""`analyze_video` pipeline: detect → group encounters → track → describe → finalize.

Every stage checkpoints so an interrupted job resumes without redoing finished work.
Artifacts (docs/ai/worker-protocol.md): detections.jsonl, encounters.json,
tracks/<id>.json, tracks/<id>.thumb.jpg, embeddings/<id>.npy, analysis.json.
"""

from __future__ import annotations

import json
import math
import time
from collections.abc import Callable, Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import numpy as np

from reefchronicle_worker import geometry
from reefchronicle_worker.adapters.base import (
    AdapterUnavailable,
    Detection,
    Seed,
    Track,
    TrackFrame,
)
from reefchronicle_worker.ids import uuid7
from reefchronicle_worker.jobs.common import (
    DEFAULT_CATEGORIES,
    adapter_provenance,
    any_mock,
    best_mask_frame,
    crops_for,
    encounter_kind,
    representative_frames,
    resolve_roles,
    save_track_thumbnail,
    track_to_dict,
    tracking_quality,
    utc_now,
    write_track,
)
from reefchronicle_worker.jobs.manager import JobContext, write_json_atomic
from reefchronicle_worker.protocol import InvalidParams, optional, require
from reefchronicle_worker.video import iter_sampled_frames, probe

ROLE_KEYS = {
    "detector": "detector",
    "segmenter": "segmenter",
    "tracker": "tracker",
    "taxonomy_classifier": "classifier",
    "embedding_extractor": "embedder",
}


@dataclass
class Settings:
    video_path: str
    categories: list[str]
    sample_fps: float = 1.0
    start_s: float = 0.0
    end_s: float | None = None
    max_tracks: int = 20
    max_side: int = 720
    detection_threshold: float = 0.3
    min_encounter_detections: int = 2
    max_gap_s: float = 3.0
    association_iou: float = 0.2
    track_pad_s: float = 1.0
    max_track_duration_s: float = 90.0
    chunk_frames: int = 48
    track_fps: float = 5.0
    reef_track_fps: float = 2.0
    track_max_side: int = 480
    nms_iou: float = 0.7
    representative_frames: int = 5
    anchor_iou: float = 0.5
    max_reseeds: int = 4
    extra: dict[str, Any] = field(default_factory=dict)

    @classmethod
    def from_params(cls, params: dict[str, Any]) -> Settings:
        video_path = require(params, "video_path", str)
        if not Path(video_path).is_file():
            raise InvalidParams(f"video not found: {video_path}", "video_path")
        categories = optional(params, "categories", list, DEFAULT_CATEGORIES)
        categories = [
            str(c).strip().lower() for c in categories if str(c).strip()
        ] or DEFAULT_CATEGORIES
        return cls(
            video_path=video_path,
            categories=categories,
            sample_fps=float(optional(params, "sample_fps", (int, float), 1.0)),
            start_s=float(optional(params, "start_s", (int, float), 0.0)),
            end_s=optional(params, "end_s", (int, float), None),
            max_tracks=int(optional(params, "max_tracks", int, 20)),
            max_side=int(optional(params, "max_side", int, 720)),
            detection_threshold=float(optional(params, "detection_threshold", (int, float), 0.3)),
            min_encounter_detections=int(optional(params, "min_encounter_detections", int, 2)),
            max_gap_s=float(optional(params, "max_gap_s", (int, float), 3.0)),
            track_pad_s=float(optional(params, "track_pad_s", (int, float), 1.0)),
            max_track_duration_s=float(
                optional(params, "max_track_duration_s", (int, float), 90.0)
            ),
            chunk_frames=int(optional(params, "chunk_frames", int, 48)),
            track_fps=float(optional(params, "track_fps", (int, float), 5.0)),
            reef_track_fps=float(optional(params, "reef_track_fps", (int, float), 2.0)),
            track_max_side=int(optional(params, "track_max_side", int, 480)),
            nms_iou=float(optional(params, "nms_iou", (int, float), 0.7)),
            representative_frames=int(optional(params, "representative_frames", int, 5)),
            anchor_iou=float(optional(params, "anchor_iou", (int, float), 0.5)),
            max_reseeds=int(optional(params, "max_reseeds", int, 4)),
        )

    def to_dict(self) -> dict[str, Any]:
        return {k: v for k, v in self.__dict__.items() if k != "extra"}


# ── Encounter grouping ───────────────────────────────────────────────────────


@dataclass
class EncounterDraft:
    encounter_id: str
    category: str
    detections: list[Detection]

    @property
    def start_s(self) -> float:
        return self.detections[0].t_s

    @property
    def end_s(self) -> float:
        return self.detections[-1].t_s

    @property
    def mean_score(self) -> float:
        return float(np.mean([d.score for d in self.detections]))

    def to_dict(self) -> dict[str, Any]:
        best = max(self.detections, key=lambda d: d.score)
        return {
            "encounter_id": self.encounter_id,
            "category": self.category,
            "kind": encounter_kind(self.category),
            "start_s": round(self.start_s, 4),
            "end_s": round(self.end_s, 4),
            "detection_count": len(self.detections),
            "mean_score": round(self.mean_score, 4),
            "seed": {"t_s": best.t_s, "box": best.box, "score": best.score},
            "first_box": self.detections[0].box,
            # Every detection of this encounter: the tracker is checked against these.
            "anchors": [
                {"t_s": d.t_s, "box": d.box, "score": round(d.score, 4)} for d in self.detections
            ],
        }


def class_agnostic_nms(detections: list[Detection], iou_threshold: float) -> list[Detection]:
    """Drop lower-scored boxes that overlap a higher-scored one in the same frame.

    Open-vocabulary detectors often emit the same box under several labels; keeping only the
    best label per object avoids duplicate encounters.
    """
    kept: list[Detection] = []
    for det in sorted(detections, key=lambda d: -d.score):
        if any(
            abs(k.t_s - det.t_s) < 1e-6 and geometry.box_iou(k.box, det.box) >= iou_threshold
            for k in kept
        ):
            continue
        kept.append(det)
    return kept


def frame_step_for(nominal_fps: float, track_fps: float) -> int:
    if nominal_fps <= 0 or track_fps <= 0:
        return 1
    return max(1, round(nominal_fps / track_fps))


def group_detections(
    detections: list[Detection],
    max_gap_s: float,
    iou_threshold: float,
    min_detections: int,
    keep_strongest: bool = False,
) -> list[EncounterDraft]:
    """Greedy temporal association: same category, overlapping/nearby boxes, small time gaps.

    ``keep_strongest`` keeps the three best groups when none has ``min_detections``. It is for
    demonstrations only: in a real run those groups are usually noise, and an empty result is
    the honest answer.
    """
    open_encounters: list[EncounterDraft] = []
    closed: list[EncounterDraft] = []
    for det in sorted(detections, key=lambda d: (d.t_s, -d.score)):
        best: EncounterDraft | None = None
        best_affinity = 0.0
        for enc in open_encounters:
            if enc.category != det.category:
                continue
            last = enc.detections[-1]
            if det.t_s - last.t_s > max_gap_s:
                continue
            if abs(det.t_s - last.t_s) < 1e-6:
                continue  # one detection per encounter per sampled frame
            iou = geometry.box_iou(det.box, last.box)
            cx1, cy1 = geometry.box_center(det.box)
            cx2, cy2 = geometry.box_center(last.box)
            dist = ((cx1 - cx2) ** 2 + (cy1 - cy2) ** 2) ** 0.5
            reach = max(last.box[2], last.box[3]) * 1.5 + 0.05
            affinity = (
                iou if iou >= iou_threshold else (0.5 * (1 - dist / reach) if dist < reach else 0.0)
            )
            if affinity > best_affinity:
                best, best_affinity = enc, affinity
        if best is None:
            open_encounters.append(EncounterDraft(uuid7(), det.category, [det]))
        else:
            best.detections.append(det)
        # Close stale encounters.
        still_open = []
        for enc in open_encounters:
            if det.t_s - enc.detections[-1].t_s > max_gap_s:
                closed.append(enc)
            else:
                still_open.append(enc)
        open_encounters = still_open
    closed.extend(open_encounters)
    kept = [e for e in closed if len(e.detections) >= min_detections]
    if keep_strongest and not kept:
        kept = sorted(closed, key=lambda e: e.mean_score, reverse=True)[:3]
    return sorted(kept, key=lambda e: e.start_s)


# ── Pipeline ────────────────────────────────────────────────────────────────


def run(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    settings = Settings.from_params(params)
    roles = resolve_roles(ctx.registry, params, ROLE_KEYS)
    detector = roles["detector"].adapter
    tracker = roles["tracker"].adapter
    classifier = roles["taxonomy_classifier"].adapter
    embedder = roles["embedding_extractor"].adapter
    provenance = adapter_provenance(*roles.values())
    mock = any_mock(provenance)
    assessor = _condition_assessor(ctx, params, mock)
    if assessor is not None:
        provenance.update(adapter_provenance(assessor))
    timings: dict[str, float] = {}

    checkpoint = ctx.load_checkpoint()
    state: dict[str, Any] = (checkpoint or {}).get("data", {}) if checkpoint else {}
    resumed_from = checkpoint.get("stage") if checkpoint else None
    if resumed_from:
        ctx.notes.append(f"resumed from stage {resumed_from}")

    # Stage: probe
    info = probe(settings.video_path)
    end_s = settings.end_s if settings.end_s is not None else info.duration_s
    if info.duration_s and end_s > info.duration_s:
        end_s = info.duration_s
    state.setdefault(
        "video",
        {
            "width": info.width,
            "height": info.height,
            "duration_s": info.duration_s,
            "nominal_fps": info.nominal_fps,
        },
    )
    ctx._video_info = state["video"]
    ctx.set_resume_state("detect", state)

    # Stage: detect
    detections_path = ctx.path("detections.jsonl")
    if state.get("detect_done"):
        detections = _read_detections(detections_path)
    else:
        t0 = time.monotonic()
        detections = _detect(ctx, settings, detector, detections_path, state, end_s)
        timings["detect_s"] = round(time.monotonic() - t0, 2)
        state["detect_done"] = True
        ctx.checkpoint("group", state)
    ctx.check_cancelled()

    # Stage: group
    ctx.set_resume_state("group", state)
    if state.get("encounters") is None:
        ctx.stage("group", "grouping detections into encounters")
        encounters = group_detections(
            detections,
            settings.max_gap_s,
            settings.association_iou,
            settings.min_encounter_detections,
            keep_strongest=mock,
        )
        encounters.sort(key=lambda e: len(e.detections) * e.mean_score, reverse=True)
        encounters = encounters[: settings.max_tracks]
        encounters.sort(key=lambda e: e.start_s)
        state["encounters"] = [e.to_dict() for e in encounters]
        ctx.write_json("encounters.json", {"encounters": state["encounters"], "mock": mock})
        ctx.checkpoint("track", state)
    encounter_dicts: list[dict[str, Any]] = state["encounters"]
    ctx.check_cancelled()

    # Stage: track
    ctx.set_resume_state("track", state)
    tracks_state: dict[str, dict[str, Any]] = state.setdefault("tracks", {})
    todo = [e for e in encounter_dicts if e["encounter_id"] not in tracks_state]
    if todo:
        ctx.stage("track", f"tracking {len(todo)} encounters")
        t0 = time.monotonic()
        taken = earlier_track_boxes(tracks_state)
        for i, enc in enumerate(todo):
            ctx.check_cancelled()
            track_dict = _track_encounter(
                ctx, settings, tracker, enc, provenance, mock, end_s, detections, taken
            )
            add_track_boxes(taken, track_dict["category"], track_dict["frames"])
            tracks_state[enc["encounter_id"]] = {
                "track_id": track_dict["track_id"],
                "path": str(ctx.path("tracks", f"{track_dict['track_id']}.json")),
                "thumbnail_path": track_dict.get("thumbnail_path"),
                "category": enc["category"],
                "quality": track_dict["tracking_quality"],
                "start_s": track_dict["start_s"],
                "end_s": track_dict["end_s"],
                "confidence": track_dict["confidence"],
            }
            ctx.progress(
                (i + 1) / len(todo),
                f"tracked {i + 1}/{len(todo)}",
                items_done=i + 1,
                items_total=len(todo),
            )
            ctx.partial(
                "track",
                "track",
                tracks_state[enc["encounter_id"]]["path"],
                track_id=track_dict["track_id"],
            )
            ctx.checkpoint("track", state)
        timings["track_s"] = round(time.monotonic() - t0, 2)
    ctx.check_cancelled()

    # Stage: describe (embeddings + taxonomy)
    ctx.set_resume_state("describe", state)
    described: dict[str, dict[str, Any]] = state.setdefault("described", {})
    todo = [e for e in encounter_dicts if e["encounter_id"] not in described]
    if todo:
        ctx.stage("describe", "extracting embeddings, identifications and coral condition")
        t0 = time.monotonic()
        for i, enc in enumerate(todo):
            ctx.check_cancelled()
            track_meta = tracks_state[enc["encounter_id"]]
            described[enc["encounter_id"]] = _describe_track(
                ctx, settings, embedder, classifier, assessor, track_meta, enc, provenance, mock
            )
            ctx.progress(
                (i + 1) / len(todo),
                f"described {i + 1}/{len(todo)}",
                items_done=i + 1,
                items_total=len(todo),
            )
            ctx.checkpoint("describe", state)
        timings["describe_s"] = round(time.monotonic() - t0, 2)

    # Stage: finalize
    ctx.stage("finalize", "writing analysis.json")
    analysis = {
        "job_id": ctx.job_id,
        "kind": "analyze_video",
        "video_path": settings.video_path,
        "video": state["video"],
        "settings": settings.to_dict(),
        "generated_at": utc_now(),
        "mock": mock,
        "demonstration_data": mock,
        "provenance": provenance,
        "detection_count": len(detections),
        "encounters": [
            {
                **enc,
                "track": tracks_state.get(enc["encounter_id"]),
                "identification": described.get(enc["encounter_id"], {}).get("identification"),
                "embedding_path": described.get(enc["encounter_id"], {}).get("embedding_path"),
                "shape": described.get(enc["encounter_id"], {}).get("shape"),
                "condition": described.get(enc["encounter_id"], {}).get("condition"),
            }
            for enc in encounter_dicts
        ],
        "timings": timings,
        "notes": ctx.notes,
    }
    ctx.write_json("analysis.json", analysis)
    return {
        "analysis_path": str(ctx.path("analysis.json")),
        "encounter_count": len(encounter_dicts),
        "detection_count": len(detections),
        "mock": mock,
        "provenance": provenance,
        "timings": timings,
    }


def _detect(
    ctx: JobContext, s: Settings, detector, out_path: Path, state: dict[str, Any], end_s: float
) -> list[Detection]:
    resume_t = float(state.get("detect_last_t_s", -1.0))
    detections: list[Detection] = []
    if resume_t >= 0:
        # Detections are written every frame but the checkpoint only every 20 frames, so after a
        # crash the file is ahead of it. Those frames run again: keep only what it covers.
        detections = [d for d in _read_detections(out_path) if d.t_s < resume_t + 1e-3]
        _write_detections(out_path, detections)
    elif out_path.exists():
        out_path.unlink()
    start = _next_sample_time(s, resume_t) if resume_t >= 0 else s.start_s
    ctx.stage("detect", "detecting objects in sampled frames")
    total = max(end_s - s.start_s, 1e-3)
    frames_done = int(state.get("detect_frames", 0))
    with out_path.open("a", encoding="utf-8") as fh:
        for frame in iter_sampled_frames(
            s.video_path, s.sample_fps, start, end_s, max_side=s.max_side
        ):
            ctx.check_cancelled()
            found = class_agnostic_nms(
                detector.detect(
                    frame.image, s.categories, frame.t_s, frame.frame_index, s.detection_threshold
                ),
                s.nms_iou,
            )
            for det in found:
                fh.write(_detection_line(det))
                detections.append(det)
            fh.flush()
            frames_done += 1
            state["detect_last_t_s"] = frame.t_s
            state["detect_frames"] = frames_done
            ctx.progress(
                (frame.t_s - s.start_s) / total,
                f"{frames_done} frames, {len(detections)} detections",
            )
            if frames_done % 20 == 0:
                ctx.checkpoint("detect", state)
    return detections


def analysis_frame_size(ctx: JobContext, max_side: int) -> tuple[int, int]:
    """(height, width) of frames after downscaling to ``max_side``."""
    video = getattr(ctx, "_video_info", None)
    if not video:
        return (0, 0)
    h, w = int(video["height"]), int(video["width"])
    scale = min(1.0, max_side / max(h, w, 1))
    return (round(h * scale), round(w * scale))


def _next_sample_time(s: Settings, done_t: float) -> float:
    """The sample time after ``done_t``, on the grid an uninterrupted run would use."""
    if s.sample_fps <= 0:
        return max(s.start_s, done_t + 1e-3)
    steps = math.floor((done_t - s.start_s) * s.sample_fps + 1e-3) + 1
    return s.start_s + max(steps, 0) / s.sample_fps


def _detection_line(det: Detection) -> str:
    return json.dumps(det.to_dict(), separators=(",", ":")) + "\n"


def _write_detections(path: Path, detections: list[Detection]) -> None:
    tmp = path.with_suffix(".tmp")
    tmp.write_text("".join(_detection_line(d) for d in detections), encoding="utf-8")
    tmp.replace(path)


def _read_detections(path: Path) -> list[Detection]:
    out: list[Detection] = []
    if not path.exists():
        return out
    for line in path.read_text("utf-8").splitlines():
        if not line.strip():
            continue
        try:
            d = json.loads(line)
        except ValueError:  # a crash can cut the last line short
            continue
        out.append(
            Detection(
                d["t_s"],
                d["frame_index"],
                d["category"],
                d["box"],
                d["score"],
                tuple(d["frame_size"]),
            )
        )
    return out


def _track_encounter(
    ctx: JobContext,
    s: Settings,
    tracker,
    enc: dict[str, Any],
    provenance: dict[str, Any],
    mock: bool,
    video_end_s: float,
    detections: list[Detection],
    taken: dict[str, list[tuple[float, list[float]]]],
) -> dict[str, Any]:
    seed = Seed(
        t_s=float(enc["seed"]["t_s"]),
        box=list(enc["seed"]["box"]),
        category=enc["category"],
        score=float(enc["seed"]["score"]),
    )
    anchors = [
        Seed(
            t_s=float(a["t_s"]),
            box=list(a["box"]),
            category=enc["category"],
            score=float(a["score"]),
        )
        for a in enc.get("anchors") or []
    ] or [seed]  # encounters checkpointed before anchors existed: track forward from the seed
    anchors, size_range = plausible_anchors(anchors)
    lo, hi = size_range
    own = {(round(a.t_s, 4), tuple(a.box or ())) for a in anchors}
    others = [
        Seed(t_s=d.t_s, box=d.box, category=d.category, score=d.score)
        for d in detections
        if d.category == enc["category"]
        and (round(d.t_s, 4), tuple(d.box)) not in own
        and lo <= d.box[2] * d.box[3] <= hi
    ]
    first = anchors[0]
    end = min(video_end_s, enc["end_s"] + s.track_pad_s, first.t_s + s.max_track_duration_s)
    if end <= first.t_s:
        end = min(video_end_s, first.t_s + 1.0)
    track_id = uuid7()
    # Reef features only move with the camera: fewer tracked frames, blended in the app.
    fps = s.reef_track_fps if encounter_kind(enc["category"]) == "REEF_FEATURE" else s.track_fps
    step = frame_step_for(float(ctx._video_info.get("nominal_fps") or 0.0), fps)
    tolerance = step / max(float(ctx._video_info.get("nominal_fps") or 0.0), 1.0) / 2 + 0.05

    def track_from(a: Seed, until: float = end, reverse: bool = False) -> list[TrackFrame]:
        return tracker.track(
            s.video_path,
            a,
            until if reverse else a.t_s,
            a.t_s if reverse else until,
            max_side=s.track_max_side,
            chunk_frames=s.chunk_frames,
            frame_step=step,
            progress=lambda p, m: ctx.progress(ctx.record.progress, m),
            should_cancel=ctx.should_cancel,
            reverse=reverse,
        )

    frames, checks, reseeds = track_with_anchors(
        track_from,
        anchors,
        end,
        tolerance,
        s.anchor_iou,
        s.max_reseeds,
        ctx.should_cancel,
        others=others,
    )
    # Lead-in: backward in time from the first detection, so the outline is there as the
    # animal enters (seeded on the detection's own frame).
    lead_start = max(s.start_s, enc["start_s"] - s.track_pad_s)
    if first.t_s - lead_start > 0.25 and not ctx.should_cancel():
        lead = track_from(first, until=lead_start, reverse=True)
        frames = [f for f in lead if f.t_s < first.t_s - 1e-6] + frames
    frames = hide_implausible_sizes(frames, size_range)
    frames = hide_duplicates(frames, taken.get(enc["category"], []), tolerance)
    ctx.check_cancelled()
    visible = [f for f in frames if f.visible]
    confidence = (
        float(np.mean([seed.score] + [f.score for f in visible])) if visible else seed.score * 0.5
    )
    frame_size = analysis_frame_size(ctx, s.track_max_side)
    if visible and visible[0].rle:
        frame_size = (int(visible[0].rle["size"][0]), int(visible[0].rle["size"][1]))
    track = Track(
        track_id=track_id,
        category=enc["category"],
        origin="AUTO",
        frames=frames,
        confidence=confidence,
        tracking_quality=tracking_quality(frames),
        frame_size=frame_size,
        notes=list(getattr(tracker, "notes", []) or []),
    )
    agreement = (
        sum(1 for c in checks if check_passed(c, s.anchor_iou)) / len(checks) if checks else 1.0
    )
    if track.tracking_quality == "GOOD" and agreement < 0.6:
        track.tracking_quality = "UNCERTAIN"
    thumb = save_track_thumbnail(
        ctx, s.video_path, track_id, frames, s.max_side, fallback=(seed.t_s, seed.box)
    )
    data = track_to_dict(
        track,
        provenance,
        mock,
        {
            "encounter_id": enc["encounter_id"],
            "thumbnail_path": thumb,
            "seed": enc["seed"],
            "detector_checks": checks,
            "detector_agreement": round(agreement, 3),
            "reseeds": reseeds,
        },
    )
    write_track(ctx, data)
    if hasattr(tracker, "notes"):
        tracker.notes.clear()
    return data


ANCHOR_SIZE_RATIO = 4.0


def plausible_anchors(anchors: list[Seed]) -> tuple[list[Seed], tuple[float, float]]:
    """Detections of a sensible size for this animal, and the box-area range that implies.

    The detector sometimes boxes a distant school as one "fish", or a speck, and grouping can
    put that box in an encounter. Box area more than 4x from the encounter's median is not
    used as a checkpoint.
    """
    areas = [a.box[2] * a.box[3] for a in anchors if a.box is not None]
    if not areas:
        return anchors, (0.0, 1.0)
    median = float(np.median(areas))
    lo, hi = median / ANCHOR_SIZE_RATIO, median * ANCHOR_SIZE_RATIO
    kept = [a for a in anchors if a.box is None or lo <= a.box[2] * a.box[3] <= hi]
    return kept or anchors, (lo, hi)


def hide_implausible_sizes(
    frames: list[TrackFrame], size_range: tuple[float, float]
) -> list[TrackFrame]:
    """Hide frames whose outline swelled (or shrank) far outside the animal's size range."""
    lo, hi = size_range
    return [
        f
        if not f.visible or lo <= f.box[2] * f.box[3] <= hi
        else TrackFrame(f.t_s, f.frame_index, f.box, [], None, f.score, visible=False)
        for f in frames
    ]


def track_with_anchors(
    track_from: Callable[[Seed, float], list[TrackFrame]],
    anchors: list[Seed],
    end: float,
    tolerance: float,
    anchor_iou: float,
    max_reseeds: int,
    should_cancel: Callable[[], bool] = lambda: False,
    others: Sequence[Seed] = (),
) -> tuple[list[TrackFrame], list[dict[str, Any]], int]:
    """Track forward from the first detection, using every later detection as a checkpoint.

    Where the outline has drifted, lost the animal or covers only part of it (box IoU with the
    detection below ``anchor_iou``), tracking restarts from the detector's box, at most
    ``max_reseeds`` times. A restart only re-tracks up to the next detection the earlier
    outline already agreed with, and keeps the earlier frames from there, so a restart costs
    the bad stretch, not the rest of the track. Stretches that still disagree are hidden.
    ``track_from(seed, until)`` tracks forward from the seed's time. Returns the frames, the
    per-detection checks and the number of restarts.

    ``others`` are this category's detections outside the encounter. Grouping by box position
    can chain neighbouring animals in a school into one encounter; when the outline disagrees
    with this encounter's detection but matches another detection at that moment, the tracker
    is on a real animal and the detection is the stray, so there is no restart.
    """

    def agrees(fs: list[TrackFrame], a: Seed) -> bool:
        return anchor_agreement(fs, a, tolerance) >= anchor_iou or on_other_animal(fs, a)

    def on_other_animal(fs: list[TrackFrame], a: Seed) -> bool:
        return any(
            abs(o.t_s - a.t_s) < 1e-3 and anchor_agreement(fs, o, tolerance) >= anchor_iou
            for o in others
        )

    frames = track_from(anchors[0], end)
    reseeds = 0
    for k, a in enumerate(anchors[1:], start=1):
        if a.t_s > end or should_cancel():
            break
        if agrees(frames, a) or reseeds >= max_reseeds:
            continue
        rejoin = next(
            (b.t_s for b in anchors[k + 1 :] if b.t_s <= end and agrees(frames, b)),
            None,
        )
        until = end if rejoin is None else rejoin
        retracked = track_from(a, until)
        before = [f for f in frames if f.t_s < a.t_s - 1e-6]
        if rejoin is None:
            frames = before + retracked
        else:
            frames = (
                before
                + [f for f in retracked if f.t_s < rejoin - 1e-6]
                + [f for f in frames if f.t_s >= rejoin - 1e-6]
            )
        reseeds += 1
    checks = []
    for a in anchors:
        if a.t_s > end:
            continue
        check: dict[str, Any] = {
            "t_s": round(a.t_s, 4),
            "iou": round(anchor_agreement(frames, a, tolerance), 3),
        }
        if check["iou"] < anchor_iou and on_other_animal(frames, a):
            check["other_animal"] = True
        checks.append(check)
    return hide_disagreeing(frames, checks, anchor_iou), checks, reseeds


def check_passed(check: dict[str, Any], threshold: float) -> bool:
    return check["iou"] >= threshold or bool(check.get("other_animal"))


def anchor_agreement(frames: list[TrackFrame], anchor: Seed, tolerance: float) -> float:
    """IoU between the tracked box nearest the detection's time and the detection's box."""
    near = [f for f in frames if abs(f.t_s - anchor.t_s) <= tolerance]
    if not near or anchor.box is None:
        return 0.0
    f = min(near, key=lambda f: abs(f.t_s - anchor.t_s))
    return geometry.box_iou(f.box, anchor.box) if f.visible else 0.0


def hide_disagreeing(
    frames: list[TrackFrame], checks: list[dict[str, Any]], threshold: float
) -> list[TrackFrame]:
    """Mark frames invisible from a failed detector check until the next passing one.

    A wrong outline is worse than none: the stretch is kept (so the timeline is continuous)
    but not drawn.
    """
    if not checks:
        return frames
    bad_from: list[tuple[float, float]] = []
    for i, c in enumerate(checks):
        if check_passed(c, threshold):
            continue
        nxt = next((d["t_s"] for d in checks[i + 1 :] if check_passed(d, threshold)), float("inf"))
        bad_from.append((c["t_s"], nxt))
    if not bad_from:
        return frames
    out = []
    for f in frames:
        if f.visible and any(a - 1e-6 <= f.t_s < b - 1e-6 for a, b in bad_from):
            f = TrackFrame(f.t_s, f.frame_index, f.box, [], None, f.score, visible=False)
        out.append(f)
    return out


DUPLICATE_IOU = 0.7


def hide_duplicates(
    frames: list[TrackFrame], taken: list[tuple[float, list[float]]], tolerance: float
) -> list[TrackFrame]:
    """Hide frames where an earlier track of the same category already outlines this animal.

    Two encounters can end up following one animal (the tracker keeps to the animal it
    started on); one outline per animal is enough.
    """
    if not taken:
        return frames
    out = []
    for f in frames:
        if f.visible and any(
            abs(t - f.t_s) <= tolerance and geometry.box_iou(box, f.box) >= DUPLICATE_IOU
            for t, box in taken
        ):
            f = TrackFrame(f.t_s, f.frame_index, f.box, [], None, f.score, visible=False)
        out.append(f)
    return out


def add_track_boxes(
    taken: dict[str, list[tuple[float, list[float]]]],
    category: str,
    frames: list[dict[str, Any]],
) -> None:
    taken.setdefault(category, []).extend(
        (float(f["t_s"]), list(f["bbox"])) for f in frames if f.get("visible", True)
    )


def earlier_track_boxes(
    tracks_state: dict[str, dict[str, Any]],
) -> dict[str, list[tuple[float, list[float]]]]:
    """Visible boxes of tracks finished before a resume, by category."""
    taken: dict[str, list[tuple[float, list[float]]]] = {}
    for t in tracks_state.values():
        try:
            data = json.loads(Path(t["path"]).read_text("utf-8"))
        except (OSError, ValueError):
            continue
        add_track_boxes(taken, data.get("category", t["category"]), data.get("frames", []))
    return taken


def _condition_assessor(ctx: JobContext, params: dict[str, Any], mock: bool):
    """The condition assessor for this run, or None.

    A mock assessor is only used when the whole run is a demonstration, so a real analysis is
    never marked as demonstration data because BioCLIP 2 is missing.
    """
    try:
        adapter = resolve_roles(ctx.registry, params, {"condition_assessor": "condition_assessor"})[
            "condition_assessor"
        ].adapter
    except AdapterUnavailable as exc:
        ctx.notes.append(f"coral condition not assessed: {exc}")
        return None
    if adapter.info().mock and not mock:
        ctx.notes.append(
            "coral condition not assessed: install bioclip-2 for possible-bleaching suggestions"
        )
        return None
    return adapter


def _describe_track(
    ctx: JobContext,
    s: Settings,
    embedder,
    classifier,
    assessor,
    track_meta: dict[str, Any],
    enc: dict[str, Any],
    provenance: dict[str, Any],
    mock: bool,
) -> dict[str, Any]:
    track_path = Path(track_meta["path"])
    track_data = json.loads(track_path.read_text("utf-8"))
    frames = [
        TrackFrame(
            f["t_s"],
            f["frame_index"],
            f["bbox"],
            f.get("polygon", []),
            f.get("rle"),
            f["score"],
            f.get("visible", True),
        )
        for f in track_data["frames"]
    ]
    reps = representative_frames(frames, s.representative_frames)
    crops, used = crops_for(s.video_path, reps)
    result: dict[str, Any] = {"frames_used": used}
    embedding = embedder.embed(crops)
    emb_path = ctx.path("embeddings", f"{track_meta['track_id']}.npy")
    np.save(str(emb_path), np.asarray(embedding, dtype=np.float32))
    result["embedding_path"] = str(emb_path)
    mask_frame = best_mask_frame(frames)
    shape = geometry.shape_descriptor(geometry.rle_to_mask(mask_frame.rle)) if mask_frame else None
    result["shape"] = shape
    identification = classifier.classify(crops, enc["category"])
    identification.frames_used = used
    ident = identification.to_dict()
    ident["provenance"] = {"taxonomy_classifier": provenance.get("taxonomy_classifier")}
    ident["mock"] = mock
    ident["verification_state"] = "AI_UNVERIFIED"
    ident["category"] = enc["category"]
    if assessor is not None and assessor.applies_to(enc["category"]):
        assessment = assessor.assess(crops, enc["category"])
        assessment.frames_used = used
        condition = assessment.to_dict()
        condition["provenance"] = {"condition_assessor": provenance.get("condition_assessor")}
        condition["mock"] = assessor.info().mock
        condition["verification_state"] = "AI_UNVERIFIED"
        result["condition"] = condition
        track_data["condition_suggestion"] = condition
    ident_path = ctx.path("tracks", f"{track_meta['track_id']}.identification.json")
    write_json_atomic(ident_path, ident)
    result["identification"] = ident
    result["identification_path"] = str(ident_path)
    # Persist descriptors in the track file too, so one file describes the track fully.
    track_data["embedding_path"] = str(emb_path)
    track_data["shape_descriptor"] = shape
    track_data["identification_path"] = str(ident_path)
    write_json_atomic(track_path, track_data)
    ctx.partial("describe", "identification", ident_path, track_id=track_meta["track_id"])
    return result
