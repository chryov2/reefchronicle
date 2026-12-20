"""Dependency-free box tracker (sparse optical flow) used when SAM 2 is unavailable.

It follows feature points inside the seed box with pyramidal Lucas-Kanade flow and updates
the box from the median point motion and scale change. It produces boxes only (no masks), so
tracks it creates are marked ``UNCERTAIN`` quality unless a segmenter refines them.
"""

from __future__ import annotations

from collections.abc import Callable

import cv2
import numpy as np

from reefchronicle_worker import geometry
from reefchronicle_worker.adapters.base import (
    AdapterInfo,
    Box,
    ProgressFn,
    Seed,
    Tracker,
    TrackFrame,
)
from reefchronicle_worker.video import frames_for_tracking

LOST_AFTER_FRAMES = 15
MIN_POINTS = 6


class FlowBoxTracker(Tracker):
    id = "opencv-flow"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="OpenCV pyramidal Lucas-Kanade box tracker",
            checkpoint=None,
            version=f"opencv-{cv2.__version__}",
            device="cpu",
            mock=False,
            params={"min_points": MIN_POINTS, "lost_after_frames": LOST_AFTER_FRAMES},
            license="Apache-2.0",
        )

    def track(
        self,
        video_path: str,
        seed: Seed,
        start_s: float,
        end_s: float,
        *,
        max_side: int,
        chunk_frames: int,
        frame_step: int = 1,
        progress: ProgressFn | None = None,
        should_cancel: Callable[[], bool] | None = None,
        reverse: bool = False,
    ) -> list[TrackFrame]:
        box: Box = seed.box or (
            geometry.clamp_box([seed.point[0] - 0.05, seed.point[1] - 0.05, 0.1, 0.1])
            if seed.point
            else [0.4, 0.4, 0.2, 0.2]
        )
        if seed.rle is not None:
            box = geometry.mask_bbox(geometry.rle_to_mask(seed.rle)) or box
        prev_gray = None
        points = None
        out: list[TrackFrame] = []
        lost = 0
        total = max(end_s - start_s, 1e-3)
        lk = {
            "winSize": (21, 21),
            "maxLevel": 3,
            "criteria": (cv2.TERM_CRITERIA_EPS | cv2.TERM_CRITERIA_COUNT, 30, 0.01),
        }
        for n, frame in enumerate(
            frames_for_tracking(
                video_path,
                start_s,
                end_s,
                max_side=max_side,
                step=max(1, frame_step),
                reverse=reverse,
            )
        ):
            if should_cancel and should_cancel():
                break
            gray = cv2.cvtColor(frame.image, cv2.COLOR_BGR2GRAY)
            h, w = gray.shape
            if (
                prev_gray is None
                or points is None
                or len(points) < MIN_POINTS
                or n % chunk_frames == 0
            ):
                points = self._features(gray, box)
                prev_gray = gray
                visible = points is not None and len(points) >= MIN_POINTS
                out.append(self._frame(frame, box, 0.8 if visible else 0.2, visible))
                continue
            nxt, status, _ = cv2.calcOpticalFlowPyrLK(prev_gray, gray, points, None, **lk)
            good_old = points.reshape(-1, 2)[status.reshape(-1) == 1]
            good_new = nxt.reshape(-1, 2)[status.reshape(-1) == 1]
            if len(good_new) < MIN_POINTS:
                lost += 1
                out.append(self._frame(frame, box, 0.1, False))
                if lost >= LOST_AFTER_FRAMES:
                    break
                prev_gray, points = gray, None
                continue
            lost = 0
            delta = np.median(good_new - good_old, axis=0).reshape(-1)
            scale = self._scale(good_old, good_new)
            cx, cy = geometry.box_center(box)
            cx += float(delta[0]) / w
            cy += float(delta[1]) / h
            bw, bh = box[2] * scale, box[3] * scale
            box = geometry.clamp_box([cx - bw / 2, cy - bh / 2, bw, bh])
            out.append(self._frame(frame, box, min(1.0, len(good_new) / 40.0 + 0.3), True))
            prev_gray, points = gray, good_new.reshape(-1, 1, 2)
            if progress and n % 10 == 0:
                progress(
                    min(abs(frame.t_s - (end_s if reverse else start_s)) / total, 1.0),
                    f"tracking {frame.t_s:.1f}s",
                )
        return out

    @staticmethod
    def _features(gray: np.ndarray, box: Box) -> np.ndarray | None:
        h, w = gray.shape
        x1, y1, x2, y2 = geometry.box_to_pixels(box, w, h)
        mask = np.zeros_like(gray)
        mask[y1:y2, x1:x2] = 255
        return cv2.goodFeaturesToTrack(
            gray, maxCorners=80, qualityLevel=0.01, minDistance=4, mask=mask
        )

    @staticmethod
    def _scale(old: np.ndarray, new: np.ndarray) -> float:
        if len(old) < 3:
            return 1.0
        rng = np.random.default_rng(0)
        idx = rng.choice(len(old), size=min(len(old), 30), replace=False)
        o, nn = old[idx].reshape(-1, 2), new[idx].reshape(-1, 2)
        d_old = np.linalg.norm(o[:, None, :] - o[None, :, :], axis=-1)
        d_new = np.linalg.norm(nn[:, None, :] - nn[None, :, :], axis=-1)
        valid = d_old > 2.0
        if not valid.any():
            return 1.0
        ratio = float(np.median(d_new[valid] / d_old[valid]))
        return float(np.clip(ratio, 0.9, 1.1))

    @staticmethod
    def _frame(frame, box: Box, score: float, visible: bool) -> TrackFrame:
        x, y, w, h = box
        polygon = [[x, y], [x + w, y], [x + w, y + h], [x, y + h]] if visible else []
        return TrackFrame(frame.t_s, frame.frame_index, box, polygon, None, score, visible)
