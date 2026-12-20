"""Deterministic mock adapters.

They need no ML dependencies and no weights. They are built for the synthetic fixture
videos (saturated moving shapes on a blue "water" background) and for tests. Everything they
produce is **demonstration data**: ``AdapterInfo.mock`` is ``True`` and jobs stamp
``"mock": true`` into every artifact.
"""

from __future__ import annotations

import hashlib
from collections.abc import Callable, Iterable, Sequence

import cv2
import numpy as np

from reefchronicle_worker import geometry
from reefchronicle_worker.adapters.base import (
    AdapterInfo,
    Box,
    ConditionAssessment,
    ConditionAssessor,
    Detection,
    Detector,
    EmbeddingExtractor,
    Identification,
    ProgressFn,
    Seed,
    Segment,
    Segmenter,
    TaxonomyClassifier,
    Tracker,
    TrackFrame,
)
from reefchronicle_worker.taxonomy import aggregate_ranks, load_taxa, softmax
from reefchronicle_worker.video import frames_for_tracking

MOCK_VERSION = "mock-1"

# Hue ranges (OpenCV 0-179) → category for the synthetic fixtures.
HUE_CATEGORIES: list[tuple[int, int, str]] = [
    (0, 8, "coral"),  # red
    (9, 22, "coral"),  # orange
    (23, 38, "fish"),  # yellow
    (39, 85, "turtle"),  # green
    (140, 170, "nudibranch"),  # magenta/purple
    (171, 179, "coral"),
]
GREY_CATEGORY = "shark"


def _category_for_hue(hue: float, saturation: float) -> str:
    if saturation < 60:
        return GREY_CATEGORY
    for lo, hi, cat in HUE_CATEGORIES:
        if lo <= hue <= hi:
            return cat
    return "fish"


def _foreground_mask(image: np.ndarray) -> np.ndarray:
    """Everything that is not blue-ish water."""
    hsv = cv2.cvtColor(image, cv2.COLOR_BGR2HSV)
    h, s, v = hsv[..., 0], hsv[..., 1], hsv[..., 2]
    water = (h >= 90) & (h <= 130) & (s > 40)
    dark = v < 25
    fg = (~water & ~dark).astype(np.uint8)
    kernel = np.ones((5, 5), np.uint8)
    fg = cv2.morphologyEx(fg, cv2.MORPH_OPEN, kernel)
    fg = cv2.morphologyEx(fg, cv2.MORPH_CLOSE, kernel)
    return fg


def _blobs(
    image: np.ndarray, min_area_frac: float = 0.0015
) -> list[tuple[Box, str, float, np.ndarray]]:
    fg = _foreground_mask(image)
    h, w = fg.shape
    n, labels, stats, _ = cv2.connectedComponentsWithStats(fg, connectivity=8)
    hsv = cv2.cvtColor(image, cv2.COLOR_BGR2HSV)
    out = []
    for i in range(1, n):
        x, y, bw, bh, area = stats[i]
        if area < min_area_frac * h * w:
            continue
        component = labels == i
        hue = float(np.median(hsv[..., 0][component]))
        sat = float(np.median(hsv[..., 1][component]))
        category = _category_for_hue(hue, sat)
        box = geometry.box_from_pixels(x, y, x + bw, y + bh, w, h)
        fill = area / float(bw * bh)
        score = round(0.55 + 0.4 * min(fill, 1.0), 3)
        out.append((box, category, score, component.astype(np.uint8)))
    return out


class MockDetector(Detector):
    id = "mock"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-color-blob-detector",
            checkpoint=None,
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
            params={"method": "hsv-foreground-connected-components"},
        )

    def detect(
        self,
        image: np.ndarray,
        categories: Sequence[str],
        t_s: float,
        frame_index: int,
        threshold: float = 0.25,
    ) -> list[Detection]:
        h, w = image.shape[:2]
        wanted = [c.lower() for c in categories] if categories else []
        detections = []
        for box, category, score, _ in _blobs(image):
            if wanted and category not in wanted and "object" not in wanted:
                # Map onto the closest requested category ("coral" → "hard coral"), else the
                # first one, so demos always show output under configured categories.
                related = [c for c in wanted if category in c or c in category]
                category = related[0] if related else wanted[0]
            if score >= threshold:
                detections.append(Detection(t_s, frame_index, category, box, score, (h, w)))
        return detections


class MockSegmenter(Segmenter):
    id = "mock"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-color-segmenter",
            checkpoint=None,
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
        )

    def segment(
        self, image: np.ndarray, box: Box | None = None, point: list[float] | None = None
    ) -> Segment:
        h, w = image.shape[:2]
        fg = _foreground_mask(image)
        if box is None and point is not None:
            # Grow a box around the point.
            box = geometry.clamp_box([point[0] - 0.08, point[1] - 0.08, 0.16, 0.16])
        if box is None:
            box = [0.25, 0.25, 0.5, 0.5]
        x1, y1, x2, y2 = geometry.box_to_pixels(box, w, h)
        region = np.zeros_like(fg)
        region[y1:y2, x1:x2] = fg[y1:y2, x1:x2]
        if point is not None:
            # Keep only the component under the point if there is one.
            px, py = int(point[0] * w), int(point[1] * h)
            _n, labels = cv2.connectedComponents(region)
            if 0 <= py < h and 0 <= px < w and labels[py, px] > 0:
                region = (labels == labels[py, px]).astype(np.uint8)
        if region.sum() < 10:
            region = geometry.ellipse_mask(box, h, w)
            score = 0.4
        else:
            score = 0.9
        return Segment(mask=region, score=score, box=geometry.mask_bbox(region) or box)


class MockTracker(Tracker):
    """Follows the blob closest to the seed box frame by frame."""

    id = "mock"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-nearest-blob-tracker",
            checkpoint=None,
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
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
        frames: list[TrackFrame] = []
        current = (
            seed.box or geometry.clamp_box([seed.point[0] - 0.05, seed.point[1] - 0.05, 0.1, 0.1])
            if (seed.box or seed.point)
            else [0.4, 0.4, 0.2, 0.2]
        )
        lost = 0
        total = max(end_s - start_s, 1e-3)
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
            _h, _w = frame.image.shape[:2]
            best = None
            best_iou = 0.0
            for box, _cat, _score, comp in _blobs(frame.image):
                iou = geometry.box_iou(box, current)
                if iou <= 0.0:
                    # Allow association by distance when the object moves fast.
                    cx1, cy1 = geometry.box_center(box)
                    cx2, cy2 = geometry.box_center(current)
                    if abs(cx1 - cx2) < current[2] and abs(cy1 - cy2) < current[3]:
                        iou = 0.01
                if iou > best_iou:
                    best, best_iou = (box, comp), iou
            if best is None:
                lost += 1
                frames.append(
                    TrackFrame(frame.t_s, frame.frame_index, current, [], None, 0.0, visible=False)
                )
            else:
                current, comp = best
                mask = comp
                frames.append(
                    TrackFrame(
                        frame.t_s,
                        frame.frame_index,
                        current,
                        geometry.mask_to_polygon(mask),
                        geometry.mask_to_rle(mask),
                        0.9 if best_iou > 0.3 else 0.6,
                        visible=True,
                    )
                )
            if progress and n % 10 == 0:
                progress(
                    min(abs(frame.t_s - (end_s if reverse else start_s)) / total, 1.0),
                    f"tracking {frame.t_s:.1f}s",
                )
            if lost > 15:
                break
        return sorted(frames, key=lambda f: f.t_s)


class MockTaxonomyClassifier(TaxonomyClassifier):
    """Deterministic pseudo-classification seeded by crop colour statistics."""

    id = "mock"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-taxonomy",
            checkpoint="data/marine_taxa.json",
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
        )

    def classify(self, crops: Iterable[np.ndarray], category: str | None = None) -> Identification:
        crops = list(crops)
        taxa = load_taxa().by_category(category)
        digest = hashlib.sha256()
        for c in crops:
            small = cv2.resize(c, (8, 8)) if c.size else np.zeros((8, 8, 3), np.uint8)
            digest.update(np.asarray(small.mean(axis=(0, 1)), dtype=np.uint8).tobytes())
        seed = int.from_bytes(digest.digest()[:4], "big")
        rng = np.random.default_rng(seed)
        scores = rng.normal(0.0, 1.0, size=len(taxa)).tolist()
        # Make the top candidate's genus moderately confident but species weak, so the
        # demo shows the "Genus sp." behaviour honestly.
        top = int(np.argmax(scores))
        scores[top] += 2.0
        same_genus = [
            i for i, t in enumerate(taxa) if t.name_at("genus") == taxa[top].name_at("genus")
        ]
        for i in same_genus:
            scores[i] += 1.0
        probs = softmax(scores, temperature=1.0)
        result = aggregate_ranks(list(zip(taxa, probs, strict=True)))
        return Identification(
            ranks=result["ranks"],
            display_name=result["display_name"],
            display_rank=result["display_rank"],
            alternatives=result["alternatives"],
            frames_used=[],
            calibrated=False,
            extra={
                "top_candidate": result["top_candidate"],
                "common_name": result["common_name"],
                "aphia_id": result["aphia_id"],
                "thresholds": result["thresholds"],
                "candidate_count": len(taxa),
            },
        )


class MockEmbeddingExtractor(EmbeddingExtractor):
    """HSV colour-histogram embedding (64-D), L2-normalized."""

    id = "mock"
    dim = 64

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-hsv-histogram",
            checkpoint=None,
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
            params={"dim": self.dim},
        )

    def embed(self, crops: Iterable[np.ndarray]) -> np.ndarray:
        acc = np.zeros(self.dim, dtype=np.float32)
        n = 0
        for crop in crops:
            if crop.size == 0:
                continue
            hsv = cv2.cvtColor(crop, cv2.COLOR_BGR2HSV)
            hist = cv2.calcHist([hsv], [0, 1], None, [16, 4], [0, 180, 0, 256]).flatten()
            acc += hist / (hist.sum() or 1.0)
            n += 1
        if n:
            acc /= n
        norm = float(np.linalg.norm(acc))
        return acc / norm if norm > 0 else acc


class MockConditionAssessor(ConditionAssessor):
    """Demonstration only: share of bright, colourless pixels as a fake bleaching score."""

    id = "mock"

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="mock-condition",
            checkpoint=None,
            version=MOCK_VERSION,
            device="cpu",
            mock=True,
        )

    def applies_to(self, category: str | None) -> bool:
        return "coral" in (category or "").lower() and "soft" not in (category or "").lower()

    def assess(
        self, crops: Iterable[np.ndarray], category: str | None = None
    ) -> ConditionAssessment:
        crops = [c for c in crops if c is not None and c.size]
        if not crops:
            return ConditionAssessment(flags={})
        shares = []
        for c in crops:
            hsv = cv2.cvtColor(c, cv2.COLOR_BGR2HSV)
            shares.append(float(((hsv[..., 1] < 46) & (hsv[..., 2] > 166)).mean()))
        score = round(float(np.mean(shares)), 4)
        return ConditionAssessment(
            flags={"possible_bleaching": {"score": score, "flag": score >= 0.5, "threshold": 0.5}}
        )
