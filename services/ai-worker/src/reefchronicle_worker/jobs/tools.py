"""Single-purpose jobs: click-to-segment, manual tracking, classify, embed, match, install."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

import numpy as np

from reefchronicle_worker import geometry, models
from reefchronicle_worker.adapters.base import (
    MatchCandidate,
    MatchQuery,
    Seed,
    Track,
    TrackFrame,
)
from reefchronicle_worker.ids import uuid7
from reefchronicle_worker.jobs.common import (
    adapter_provenance,
    any_mock,
    best_mask_frame,
    crops_for,
    load_npy,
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
from reefchronicle_worker.video import frame_at, probe


def _video(params: dict[str, Any]) -> str:
    path = require(params, "video_path", str)
    if not Path(path).is_file():
        raise InvalidParams(f"video not found: {path}", "video_path")
    return path


def _load_track_frames(track_path: str) -> tuple[dict[str, Any], list[TrackFrame]]:
    if not Path(track_path).is_file():
        raise InvalidParams(f"track file not found: {track_path}", "track_path")
    data = json.loads(Path(track_path).read_text("utf-8"))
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
        for f in data.get("frames", [])
    ]
    return data, frames


# ── segment_point ───────────────────────────────────────────────────────────


def segment_point(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    video_path = _video(params)
    t_s = float(require(params, "t_s", (int, float)))
    point = optional(params, "point", list, None)
    box = optional(params, "box", list, None)
    if point is None and box is None:
        raise InvalidParams("either 'point' or 'box' is required", "point")
    max_side = int(optional(params, "max_side", int, 720))
    roles = resolve_roles(ctx.registry, params, {"segmenter": "segmenter"})
    segmenter = roles["segmenter"].adapter
    provenance = adapter_provenance(*roles.values())
    ctx.stage("segment", f"segmenting at {t_s:.2f}s")
    frame = frame_at(video_path, t_s, max_side=max_side)
    ctx.check_cancelled()
    segment = segmenter.segment(frame.image, box=box, point=point)
    h, w = segment.mask.shape[:2]
    result = {
        "t_s": frame.t_s,
        "frame_index": frame.frame_index,
        "frame_size": [h, w],
        "box": segment.box or geometry.mask_bbox(segment.mask),
        "polygon": geometry.mask_to_polygon(segment.mask),
        "rle": geometry.mask_to_rle(segment.mask),
        "score": round(float(segment.score), 4),
        "shape": geometry.shape_descriptor(segment.mask),
        "provenance": provenance,
        "mock": any_mock(provenance),
        "generated_at": utc_now(),
    }
    path = ctx.write_json("segment.json", result)
    return {
        "segment_path": str(path),
        "score": result["score"],
        "box": result["box"],
        "mock": result["mock"],
    }


# ── track_object ────────────────────────────────────────────────────────────


def track_object(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    video_path = _video(params)
    seed_params = require(params, "seed", dict)
    t_s = float(require(seed_params, "t_s", (int, float)))
    seed = Seed(
        t_s=t_s,
        box=seed_params.get("box"),
        point=seed_params.get("point"),
        rle=seed_params.get("rle"),
        category=str(seed_params.get("category") or params.get("category") or "object"),
    )
    if seed.box is None and seed.point is None and seed.rle is None:
        raise InvalidParams("seed needs 'box', 'point' or 'rle'", "seed")
    info = probe(video_path)
    duration = info.duration_s or float(optional(params, "end_s", (int, float), t_s + 30.0))
    start_s = float(optional(params, "start_s", (int, float), max(0.0, t_s - 5.0)))
    end_s = float(optional(params, "end_s", (int, float), min(duration, t_s + 30.0)))
    direction = str(optional(params, "direction", str, "both"))
    max_side = int(optional(params, "max_side", int, 720))
    chunk_frames = int(optional(params, "chunk_frames", int, 48))
    track_fps = float(optional(params, "track_fps", (int, float), 5.0))
    frame_step = (
        max(1, round(info.nominal_fps / track_fps)) if info.nominal_fps and track_fps else 1
    )
    track_id = str(optional(params, "track_id", str, uuid7()))
    origin = str(optional(params, "origin", str, "MANUAL"))
    roles = resolve_roles(ctx.registry, params, {"tracker": "tracker", "segmenter": "segmenter"})
    tracker = roles["tracker"].adapter
    provenance = adapter_provenance(roles["tracker"], roles["segmenter"])
    mock = any_mock(provenance)

    # If only a point was given and a segmenter exists, turn it into a mask seed first.
    if seed.box is None and seed.rle is None and seed.point is not None:
        frame = frame_at(video_path, t_s, max_side=max_side)
        segment = roles["segmenter"].adapter.segment(frame.image, point=seed.point)
        seed.rle = geometry.mask_to_rle(segment.mask)
        seed.box = segment.box

    ctx.stage("track", f"tracking from {t_s:.2f}s")
    frames: list[TrackFrame] = []
    if direction in {"forward", "both"}:
        frames = tracker.track(
            video_path,
            seed,
            t_s,
            end_s,
            max_side=max_side,
            chunk_frames=chunk_frames,
            frame_step=frame_step,
            progress=lambda p, m: ctx.progress(p * (0.5 if direction == "both" else 1.0), m),
            should_cancel=ctx.should_cancel,
        )
    ctx.check_cancelled()
    if direction in {"backward", "both"} and t_s - start_s > 0.25:
        backward = tracker.track(
            video_path,
            seed,
            start_s,
            t_s,
            max_side=max_side,
            chunk_frames=chunk_frames,
            frame_step=frame_step,
            progress=lambda p, m: ctx.progress(0.5 + p * 0.5, m),
            should_cancel=ctx.should_cancel,
            reverse=True,
        )
        frames = [f for f in backward if f.t_s < t_s - 1e-6] + frames
    ctx.check_cancelled()
    visible = [f for f in frames if f.visible]
    frame_size = (0, 0)
    if visible and visible[0].rle:
        frame_size = (int(visible[0].rle["size"][0]), int(visible[0].rle["size"][1]))
    track = Track(
        track_id=track_id,
        category=seed.category,
        origin=origin,
        frames=frames,
        confidence=float(np.mean([f.score for f in visible])) if visible else 0.0,
        tracking_quality=tracking_quality(frames),
        frame_size=frame_size,
        notes=list(getattr(tracker, "notes", []) or []),
    )
    thumb = save_track_thumbnail(ctx, video_path, track_id, frames, max_side)
    data = track_to_dict(
        track,
        provenance,
        mock,
        {"thumbnail_path": thumb, "seed": {"t_s": t_s, "box": seed.box, "point": seed.point}},
    )
    path = write_track(ctx, data)
    if hasattr(tracker, "notes"):
        tracker.notes.clear()
    return {
        "track_id": track_id,
        "track_path": str(path),
        "thumbnail_path": thumb,
        "start_s": data["start_s"],
        "end_s": data["end_s"],
        "frame_count": data["frame_count"],
        "tracking_quality": data["tracking_quality"],
        "mock": mock,
    }


# ── classify_track / embed_track ────────────────────────────────────────────


def classify_track(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    video_path = _video(params)
    track_path = require(params, "track_path", str)
    max_frames = int(optional(params, "max_frames", int, 5))
    max_side = int(optional(params, "max_side", int, 720))
    category = optional(params, "category", str, None)
    data, frames = _load_track_frames(track_path)
    roles = resolve_roles(ctx.registry, params, {"taxonomy_classifier": "classifier"})
    classifier = roles["taxonomy_classifier"].adapter
    provenance = adapter_provenance(*roles.values())
    ctx.stage("classify", "collecting representative frames")
    crops, used = crops_for(video_path, representative_frames(frames, max_frames), max_side)
    ctx.progress(0.5, f"classifying {len(crops)} crops")
    ctx.check_cancelled()
    identification = classifier.classify(crops, category or data.get("category"))
    identification.frames_used = used
    ident = identification.to_dict()
    ident.update(
        {
            "provenance": provenance,
            "mock": any_mock(provenance),
            "verification_state": "AI_UNVERIFIED",
            "category": category or data.get("category"),
            "track_id": data.get("track_id"),
            "generated_at": utc_now(),
        }
    )
    path = ctx.write_json("identification.json", ident)
    return {
        "identification_path": str(path),
        "display_name": ident["display_name"],
        "display_rank": ident["display_rank"],
        "mock": ident["mock"],
    }


def embed_track(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    video_path = _video(params)
    track_path = require(params, "track_path", str)
    max_frames = int(optional(params, "max_frames", int, 5))
    max_side = int(optional(params, "max_side", int, 720))
    data, frames = _load_track_frames(track_path)
    roles = resolve_roles(ctx.registry, params, {"embedding_extractor": "embedder"})
    embedder = roles["embedding_extractor"].adapter
    provenance = adapter_provenance(*roles.values())
    ctx.stage("embed", "collecting representative frames")
    crops, used = crops_for(video_path, representative_frames(frames, max_frames), max_side)
    ctx.check_cancelled()
    embedding = np.asarray(embedder.embed(crops), dtype=np.float32)
    track_id = data.get("track_id") or Path(track_path).stem
    emb_path = ctx.path("embeddings", f"{track_id}.npy")
    np.save(str(emb_path), embedding)
    mask_frame = best_mask_frame(frames)
    shape = geometry.shape_descriptor(geometry.rle_to_mask(mask_frame.rle)) if mask_frame else None
    shape_path = ctx.write_json(
        "shape.json",
        {
            "track_id": track_id,
            "shape": shape,
            "frames_used": used,
            "provenance": provenance,
            "mock": any_mock(provenance),
        },
    )
    return {
        "embedding_path": str(emb_path),
        "shape_path": str(shape_path),
        "dim": int(embedding.shape[0]),
        "frames_used": used,
        "mock": any_mock(provenance),
    }


# ── match_candidates ────────────────────────────────────────────────────────


def _embedding_from(spec: dict[str, Any], key: str) -> np.ndarray | None:
    inline = spec.get("embedding")
    if isinstance(inline, list):
        return np.asarray(inline, dtype=np.float32)
    path = spec.get(key)
    return load_npy(path) if isinstance(path, str) else None


def match_candidates(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    query_params = require(params, "query", dict)
    candidate_params = require(params, "candidates", list)
    method = str(optional(params, "method", str, "COMBINED")).upper()
    roles = resolve_roles(ctx.registry, params, {"reidentifier": "reidentifier"})
    reid = roles["reidentifier"].adapter
    query = MatchQuery(
        embedding=_embedding_from(query_params, "embedding_path"),
        shape=query_params.get("shape"),
        taxon=query_params.get("taxon"),
        plot_id=query_params.get("plot_id"),
        depth_m=query_params.get("depth_m"),
        landmarks=[str(x) for x in query_params.get("landmarks", [])],
    )
    candidates = []
    for c in candidate_params:
        if not isinstance(c, dict) or "entity_id" not in c:
            raise InvalidParams("each candidate needs an 'entity_id'", "candidates")
        embeddings = []
        for p in c.get("embedding_paths", []) or []:
            e = load_npy(p)
            if e is not None:
                embeddings.append(e)
        for e in c.get("embeddings", []) or []:
            embeddings.append(np.asarray(e, dtype=np.float32))
        candidates.append(
            MatchCandidate(
                entity_id=str(c["entity_id"]),
                code=c.get("code"),
                embeddings=embeddings,
                shape=c.get("shape"),
                taxon=c.get("taxon"),
                plot_id=c.get("plot_id"),
                depth_m=c.get("depth_m"),
                landmarks=[str(x) for x in c.get("landmarks", [])],
            )
        )
    ctx.stage("match", f"scoring {len(candidates)} candidates ({method})")
    try:
        ranked = reid.rank(query, candidates, method)
    except ValueError as exc:
        raise InvalidParams(str(exc), "method") from exc
    provenance = adapter_provenance(*roles.values())
    result = {
        "method": method,
        "candidates": [m.to_dict() for m in ranked],
        "query": {
            "has_embedding": query.embedding is not None,
            "has_shape": bool(query.shape),
            "taxon": query.taxon,
            "plot_id": query.plot_id,
            "depth_m": query.depth_m,
            "landmarks": query.landmarks,
        },
        "status": "UNVERIFIED",
        "provenance": provenance,
        "mock": bool(query_params.get("mock", False)),
        "generated_at": utc_now(),
    }
    path = ctx.write_json("matches.json", result)
    return {
        "matches_path": str(path),
        "candidate_count": len(ranked),
        "top": result["candidates"][:3],
        "method": method,
    }


# ── model_install ───────────────────────────────────────────────────────────


def model_install(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    model_id = require(params, "model_id", str)
    spec = models.get(model_id)
    if spec is None:
        raise InvalidParams(f"unknown model {model_id!r}; see models.list", "model_id")
    ctx.stage("download", f"installing {spec.repo_id}")
    if spec.installed():
        snap = spec.snapshot_path()
        return {
            "model_id": model_id,
            "installed": True,
            "path": str(snap),
            "already_installed": True,
        }
    snap = models.install(
        spec, progress=lambda p, m: ctx.progress(p, m), should_cancel=ctx.should_cancel
    )
    write_json_atomic(
        ctx.path("install.json"),
        {"model_id": model_id, "path": str(snap), "installed_at": utc_now()},
    )
    return {
        "model_id": model_id,
        "installed": True,
        "path": str(snap),
        "size_bytes": spec.size_bytes,
    }


def validate_matching(ctx: JobContext, params: dict[str, Any]) -> dict[str, Any]:
    """Scientific validation: compares appearance-only, location-only and combined matching."""
    from reefchronicle_worker import validation

    dataset = require(params, "dataset_path", str)
    if not Path(dataset).is_file():
        raise InvalidParams(f"dataset not found: {dataset}", "dataset_path")
    out_dir = str(optional(params, "out_dir", str, str(ctx.path("validation"))))
    threshold = int(optional(params, "threshold", int, validation.DEFAULT_THRESHOLD))
    gallery = str(optional(params, "gallery", str, "earlier"))
    if gallery not in ("earlier", "other_surveys"):
        raise InvalidParams("gallery must be 'earlier' or 'other_surveys'", "gallery")
    ctx.stage("evaluate", "evaluating three matching methods")
    result = validation.run(
        dataset, out_dir, threshold, gallery, int(optional(params, "bootstrap", int, 1000))
    )
    ctx.progress(1.0, "done")
    return {"summary": result["summary"], "files": result["files"]}
