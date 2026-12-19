"""Synthetic fixture videos for tests: saturated moving shapes on blue water.

The mock adapters are designed around these clips. H.264 is produced through the ffmpeg CLI
(on PATH); OpenCV's own writer is the fallback.
"""

from __future__ import annotations

import os
import shutil
import subprocess
from dataclasses import dataclass
from pathlib import Path

import cv2
import numpy as np

WATER = (140, 90, 30)  # BGR: deep blue


@dataclass(frozen=True)
class Actor:
    name: str
    color: tuple[int, int, int]  # BGR
    start: tuple[float, float]  # normalized center at t=0
    velocity: tuple[float, float]  # normalized units per second
    size: tuple[float, float]  # normalized half-axes
    appear_s: float = 0.0
    vanish_s: float | None = None
    shape: str = "ellipse"

    def center_at(self, t: float) -> tuple[float, float]:
        return (self.start[0] + self.velocity[0] * t, self.start[1] + self.velocity[1] * t)

    def visible_at(self, t: float) -> bool:
        if t < self.appear_s:
            return False
        return self.vanish_s is None or t < self.vanish_s


DEFAULT_ACTORS = (
    # A green "turtle" crossing left→right.
    Actor("turtle", (60, 200, 60), (0.12, 0.45), (0.11, 0.02), (0.07, 0.05), appear_s=0.5),
    # A grey "shark" moving right→left in the upper part, appearing later.
    Actor(
        "shark",
        (150, 150, 150),
        (0.9, 0.2),
        (-0.13, 0.0),
        (0.09, 0.035),
        appear_s=2.0,
        vanish_s=5.5,
    ),
    # A static orange "coral" at the bottom.
    Actor("coral", (40, 110, 240), (0.75, 0.82), (0.0, 0.0), (0.06, 0.06), shape="rect"),
)


def render_frame(t: float, width: int, height: int, actors=DEFAULT_ACTORS) -> np.ndarray:
    frame = np.empty((height, width, 3), dtype=np.uint8)
    frame[:] = WATER
    # Slight vertical gradient so the water is not perfectly flat.
    grad = (np.linspace(0, 25, height, dtype=np.float32)).reshape(-1, 1, 1)
    frame = np.clip(frame.astype(np.float32) + grad, 0, 255).astype(np.uint8)
    for actor in actors:
        if not actor.visible_at(t):
            continue
        cx, cy = actor.center_at(t)
        ax, ay = int(actor.size[0] * width), int(actor.size[1] * height)
        center = (int(cx * width), int(cy * height))
        if actor.shape == "rect":
            cv2.rectangle(
                frame,
                (center[0] - ax, center[1] - ay),
                (center[0] + ax, center[1] + ay),
                actor.color,
                -1,
            )
        else:
            cv2.ellipse(frame, center, (ax, ay), 0, 0, 360, actor.color, -1)
    return frame


def expected_box(actor: Actor, t: float) -> list[float]:
    cx, cy = actor.center_at(t)
    return [cx - actor.size[0], cy - actor.size[1], 2 * actor.size[0], 2 * actor.size[1]]


def make_synthetic_video(
    path: str | os.PathLike[str],
    duration_s: float = 6.0,
    fps: float = 24.0,
    size: tuple[int, int] = (640, 360),
    actors=DEFAULT_ACTORS,
) -> str:
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    width, height = size
    n_frames = round(duration_s * fps)
    ffmpeg = shutil.which(os.environ.get("REEFCHRONICLE_FFMPEG", "ffmpeg"))
    if ffmpeg:
        cmd = [
            ffmpeg,
            "-y",
            "-loglevel",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgr24",
            "-s",
            f"{width}x{height}",
            "-r",
            str(fps),
            "-i",
            "-",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
            "-movflags",
            "+faststart",
            str(path),
        ]
        proc = subprocess.Popen(cmd, stdin=subprocess.PIPE)
        assert proc.stdin is not None
        for i in range(n_frames):
            proc.stdin.write(render_frame(i / fps, width, height, actors).tobytes())
        proc.stdin.close()
        if proc.wait() == 0 and path.exists():
            return str(path)
    writer = cv2.VideoWriter(str(path), cv2.VideoWriter_fourcc(*"mp4v"), fps, (width, height))
    for i in range(n_frames):
        writer.write(render_frame(i / fps, width, height, actors))
    writer.release()
    return str(path)
