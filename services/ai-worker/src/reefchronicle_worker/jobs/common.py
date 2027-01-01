"""Helpers shared by job implementations: tracks on disk, crops, provenance."""

from __future__ import annotations

from datetime import UTC, datetime
from pathlib import Path
from typing import Any

import numpy as np

from reefchronicle_worker import geometry
from reefchronicle_worker.adapters.base import Adapter, Track, TrackFrame
from reefchronicle_worker.adapters.registry import AdapterRegistry, Resolved
from reefchronicle_worker.jobs.manager import JobContext, write_json_atomic
from reefchronicle_worker.video import downscale, frame_at, save_jpeg

# Longest side of a crop passed to a model. Models resize to a few hundred pixels anyway.
MAX_CROP_SIDE = 1024

DEFAULT_CATEGORIES = [
    "turtle",
    "shark",
    "ray",
    "fish",
    "octopus",
    "jellyfish",
    "crustacean",
    "nudibranch",
    "hard coral",
    "soft coral",
    "branching coral",
    "massive coral",
    "plate coral",
    "sea fan",
    "anemone",
    "algae",
    "restoration structure",
    "marine debris",
    "diver",
]

MOBILE_CATEGORIES = {
    "turtle",
    "shark",
    "ray",
    "fish",
    "octopus",
    "jellyfish",
    "crustacean",
    "nudibranch",
    "diver",
}

TAXON_CATEGORIES = {
    "turtle",
    "shark",
    "ray",
    "fish",
    "octopus",
    "jellyfish",
    "crustacean",
    "nudibranch",
    "hard coral",
    "soft coral",
    "branching coral",
    "massive coral",
    "plate coral",
    "sea fan",
    "anemone",
    "algae",
    "coral",
}


def encounter_kind(category: str) -> str:
    c = category.lower()
    if c == "diver":
        return "DIVER"
    if "debris" in c:
        return "DEBRIS"
    if c in MOBILE_CATEGORIES:
        return "ANIMAL_SIGHTING"
    if "coral" in c or c in {"sea fan", "anemone", "algae", "restoration structure"}:
        return "REEF_FEATURE"
    return "OTHER"


def utc_now() -> str:
    return datetime.now(UTC).isoformat(timespec="seconds").replace("+00:00", "Z")


def adapter_provenance(*resolved: Resolved | Adapter | None) -> dict[str, Any]:
    out: dict[str, Any] = {}
    for item in resolved:
        if item is None:
            continue
        adapter = item.adapter if isinstance(item, Resolved) else item
        info = adapter.info()
        out[info.role] = info.to_dict()
    return out


def any_mock(provenance: dict[str, Any]) -> bool:
    return any(bool(v.get("mock")) for v in provenance.values() if isinstance(v, dict))


def tracking_quality(frames: list[TrackFrame]) -> str:
    if not frames:
        return "LOST"
    visible = [f for f in frames if f.visible]
    ratio = len(visible) / len(frames)
    mean_score = float(np.mean([f.score for f in visible])) if visible else 0.0
    if ratio >= 0.8 and mean_score >= 0.6:
        return "GOOD"
    if ratio >= 0.4:
        return "UNCERTAIN"
    return "LOST"


def track_to_dict(
    track: Track, provenance: dict[str, Any], mock: bool, extra: dict[str, Any] | None = None
) -> dict[str, Any]:
    visible = track.visible_frames()
    data = {
        "track_id": track.track_id,
        "category": track.category,
        "origin": track.origin,
        "start_s": round(track.start_s, 4),
        "end_s": round(track.end_s, 4),
        "frame_count": len(track.frames),
        "visible_frame_count": len(visible),
        "confidence": round(float(track.confidence), 4),
        "tracking_quality": track.tracking_quality,
        "frame_size": list(track.frame_size),
        "bbox_first": [round(v, 5) for v in visible[0].box] if visible else None,
        "frames": [f.to_dict() for f in track.frames],
        "notes": track.notes,
        "provenance": provenance,
        "mock": mock,
        "generated_at": utc_now(),
    }
    if extra:
        data.update(extra)
    return data


def write_track(ctx: JobContext, track_dict: dict[str, Any]) -> Path:
    path = ctx.path("tracks", f"{track_dict['track_id']}.json")
    write_json_atomic(path, track_dict)
    return path


def representative_frames(frames: list[TrackFrame], count: int = 5) -> list[TrackFrame]:
    """Spread picks across the visible part of a track, preferring confident frames."""
    visible = [f for f in frames if f.visible and f.box[2] > 0 and f.box[3] > 0]
    if not visible:
        return []
    if len(visible) <= count:
        return visible
    picks: list[TrackFrame] = []
    step = len(visible) / count
    for i in range(count):
        window = visible[int(i * step) : int((i + 1) * step)] or [visible[int(i * step)]]
        picks.append(max(window, key=lambda f: f.score * (f.box[2] * f.box[3]) ** 0.5))
    return picks


def crops_for(video_path: str, frames: list[TrackFrame]) -> tuple[list[np.ndarray], list[float]]:
    """Crops for naming, embedding and condition, cut from the original-resolution frame.

    Boxes are normalized, so they fit any frame size. Cutting from the small analysis frame
    would leave a distant animal only a few dozen pixels wide.
    """
    crops: list[np.ndarray] = []
    used: list[float] = []
    for f in frames:
        try:
            frame = frame_at(video_path, f.t_s)
        except Exception:
            continue
        crop = geometry.crop(frame.image, f.box, pad=0.15)
        if crop.size == 0 or min(crop.shape[:2]) < 8:
            continue
        crops.append(downscale(crop, MAX_CROP_SIDE))
        used.append(f.t_s)
    return crops, used


def best_mask_frame(frames: list[TrackFrame]) -> TrackFrame | None:
    with_mask = [f for f in frames if f.visible and f.rle]
    if not with_mask:
        return None
    return max(with_mask, key=lambda f: geometry.rle_area(f.rle) * f.score)


def save_track_thumbnail(
    ctx: JobContext,
    video_path: str,
    track_id: str,
    frames: list[TrackFrame],
    max_side: int,
    fallback: tuple[float, list[float]] | None = None,
) -> str | None:
    """``fallback`` is the detection's (time, box), used when every tracked frame is hidden,
    so the diver still sees what the AI found."""
    reps = representative_frames(frames, count=1)
    if reps:
        t_s, box = reps[0].t_s, reps[0].box
    elif fallback:
        t_s, box = fallback
    else:
        return None
    try:
        frame = frame_at(video_path, t_s, max_side=max_side)
    except Exception:
        return None
    crop = geometry.crop(frame.image, box, pad=0.25)
    if crop.size == 0:
        return None
    return save_jpeg(downscale(crop, 320), ctx.path("tracks", f"{track_id}.thumb.jpg"))


def resolve_roles(
    registry: AdapterRegistry, params: dict[str, Any], roles: dict[str, str]
) -> dict[str, Resolved]:
    """roles: {role: param_key}. Missing key → auto selection."""
    resolved = {}
    for role, key in roles.items():
        requested = params.get(key)
        if requested is not None and not isinstance(requested, str):
            from reefchronicle_worker.protocol import InvalidParams

            raise InvalidParams(f"'{key}' must be a string adapter id", key)
        resolved[role] = registry.resolve(role, requested)
    return resolved


def load_npy(path: str | Path) -> np.ndarray | None:
    try:
        return np.load(str(path))
    except (OSError, ValueError):
        return None
