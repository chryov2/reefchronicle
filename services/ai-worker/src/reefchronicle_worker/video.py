"""Video access for the worker.

Frames are read directly from disk with OpenCV. Timing uses presentation timestamps
(``CAP_PROP_POS_MSEC``) and never assumes a constant frame rate. Nothing here crosses
the protocol stream: callers write artifacts to the workspace and return paths.
"""

from __future__ import annotations

import os
import subprocess
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from pathlib import Path

import cv2
import numpy as np


class VideoError(Exception):
    pass


@dataclass(frozen=True)
class VideoInfo:
    path: str
    width: int
    height: int
    duration_s: float
    nominal_fps: float
    frame_count: int


@dataclass(frozen=True)
class Frame:
    t_s: float
    frame_index: int
    image: np.ndarray  # BGR uint8 (h, w, 3)

    @property
    def rgb(self) -> np.ndarray:
        return cv2.cvtColor(self.image, cv2.COLOR_BGR2RGB)


def probe(path: str | os.PathLike[str]) -> VideoInfo:
    path = str(path)
    if not Path(path).is_file():
        raise VideoError(f"video not found: {path}")
    cap = cv2.VideoCapture(path)
    try:
        if not cap.isOpened():
            raise VideoError(f"cannot open video: {path}")
        width = int(cap.get(cv2.CAP_PROP_FRAME_WIDTH))
        height = int(cap.get(cv2.CAP_PROP_FRAME_HEIGHT))
        fps = float(cap.get(cv2.CAP_PROP_FPS)) or 0.0
        frame_count = int(cap.get(cv2.CAP_PROP_FRAME_COUNT))
        duration = frame_count / fps if fps > 0 and frame_count > 0 else 0.0
    finally:
        cap.release()
    if duration <= 0:
        duration = _ffprobe_duration(path)
    return VideoInfo(path, width, height, duration, fps, frame_count)


def _ffprobe_duration(path: str) -> float:
    ffprobe = os.environ.get("REEFCHRONICLE_FFPROBE", "ffprobe")
    try:
        out = subprocess.run(
            [
                ffprobe,
                "-v",
                "error",
                "-show_entries",
                "format=duration",
                "-of",
                "default=noprint_wrappers=1:nokey=1",
                path,
            ],
            capture_output=True,
            text=True,
            timeout=30,
            check=False,
        )
        return float(out.stdout.strip() or 0.0)
    except (OSError, ValueError, subprocess.TimeoutExpired):
        return 0.0


def iter_sampled_frames(
    path: str,
    sample_fps: float = 1.0,
    start_s: float = 0.0,
    end_s: float | None = None,
    max_side: int | None = None,
) -> Iterator[Frame]:
    """Yield frames at roughly ``sample_fps`` using presentation timestamps.

    Frames are decoded sequentially (no seeking per sample, which is slow and imprecise
    for long-GOP footage) and emitted when their timestamp crosses the next sample time.
    """
    cap = cv2.VideoCapture(path)
    if not cap.isOpened():
        raise VideoError(f"cannot open video: {path}")
    interval = 1.0 / sample_fps if sample_fps > 0 else 0.0
    try:
        if start_s > 0:
            cap.set(cv2.CAP_PROP_POS_MSEC, start_s * 1000.0)
        next_t = start_s
        index = int(cap.get(cv2.CAP_PROP_POS_FRAMES))
        last_t = -1.0
        while True:
            ok, image = cap.read()
            if not ok or image is None:
                break
            t_ms = cap.get(cv2.CAP_PROP_POS_MSEC)
            # POS_MSEC is the timestamp of the *next* frame in some backends; subtract one
            # frame duration when it looks ahead of the frame just read.
            t_s = max(0.0, t_ms / 1000.0)
            if t_s <= last_t:  # unreliable timestamps: fall back to nominal fps
                fps = cap.get(cv2.CAP_PROP_FPS) or 30.0
                t_s = last_t + 1.0 / fps
            last_t = t_s
            frame_index = index
            index += 1
            if end_s is not None and t_s > end_s:
                break
            if t_s + 1e-6 >= next_t:
                if max_side:
                    image = downscale(image, max_side)
                yield Frame(t_s=round(t_s, 4), frame_index=frame_index, image=image)
                if interval > 0:
                    while next_t <= t_s + 1e-6:
                        next_t += interval
                else:
                    next_t = t_s
    finally:
        cap.release()


def frames_for_tracking(
    path: str,
    start_s: float,
    end_s: float,
    max_side: int | None = None,
    step: int = 1,
    reverse: bool = False,
) -> Iterable[Frame]:
    """Frames for a tracker: forward from ``start_s``, or backward from ``end_s``.

    Video decodes forward only, so a backward pass holds the downscaled frames of
    [start_s, end_s] in memory (about 175 MB for 90 s at 5 fps and 480 px).
    """
    frames = iter_frames_between(path, start_s, end_s, max_side=max_side, step=step)
    return list(frames)[::-1] if reverse else frames


def iter_frames_between(
    path: str, start_s: float, end_s: float, max_side: int | None = None, step: int = 1
) -> Iterator[Frame]:
    """Yield every ``step``-th decoded frame whose timestamp is within [start_s, end_s]."""
    cap = cv2.VideoCapture(path)
    if not cap.isOpened():
        raise VideoError(f"cannot open video: {path}")
    try:
        if start_s > 0:
            cap.set(cv2.CAP_PROP_POS_MSEC, max(0.0, start_s - 0.5) * 1000.0)
        index = int(cap.get(cv2.CAP_PROP_POS_FRAMES))
        n = 0
        last_t = -1.0
        while True:
            ok, image = cap.read()
            if not ok or image is None:
                break
            t_s = max(0.0, cap.get(cv2.CAP_PROP_POS_MSEC) / 1000.0)
            if t_s <= last_t:
                t_s = last_t + 1.0 / (cap.get(cv2.CAP_PROP_FPS) or 30.0)
            last_t = t_s
            frame_index = index
            index += 1
            if t_s < start_s - 1e-6:
                continue
            if t_s > end_s + 1e-6:
                break
            if n % step == 0:
                if max_side:
                    image = downscale(image, max_side)
                yield Frame(t_s=round(t_s, 4), frame_index=frame_index, image=image)
            n += 1
    finally:
        cap.release()


def frame_at(path: str, t_s: float, max_side: int | None = None) -> Frame:
    """The first decoded frame at or after ``t_s``."""
    for frame in iter_frames_between(path, t_s, t_s + 2.0, max_side=max_side):
        return frame
    # Fall back to the last frame of the video.
    last: Frame | None = None
    for frame in iter_frames_between(path, max(0.0, t_s - 2.0), t_s + 2.0, max_side=max_side):
        last = frame
    if last is None:
        raise VideoError(f"no frame at {t_s:.3f}s in {path}")
    return last


def downscale(image: np.ndarray, max_side: int) -> np.ndarray:
    h, w = image.shape[:2]
    scale = max_side / max(h, w)
    if scale >= 1.0:
        return image
    return cv2.resize(image, (round(w * scale), round(h * scale)), interpolation=cv2.INTER_AREA)


def save_jpeg(image: np.ndarray, path: str | os.PathLike[str], quality: int = 85) -> str:
    Path(path).parent.mkdir(parents=True, exist_ok=True)
    cv2.imwrite(str(path), image, [int(cv2.IMWRITE_JPEG_QUALITY), quality])
    return str(path)
