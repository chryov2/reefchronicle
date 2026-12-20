"""Mask, box and polygon utilities shared by adapters and jobs.

Conventions (docs/ai/worker-protocol.md):
- boxes are ``[x, y, w, h]`` normalized to ``[0, 1]`` of the frame
- polygons are lists of ``[x, y]`` normalized points
- masks are COCO-style uncompressed RLE ``{"size": [h, w], "counts": [...]}`` in
  column-major (Fortran) order, like pycocotools
"""

from __future__ import annotations

from typing import Any

import cv2
import numpy as np

Box = list[float]
Polygon = list[list[float]]


# ── Boxes ───────────────────────────────────────────────────────────────────


def box_iou(a: Box, b: Box) -> float:
    ax1, ay1, aw, ah = a
    bx1, by1, bw, bh = b
    ax2, ay2, bx2, by2 = ax1 + aw, ay1 + ah, bx1 + bw, by1 + bh
    iw = max(0.0, min(ax2, bx2) - max(ax1, bx1))
    ih = max(0.0, min(ay2, by2) - max(ay1, by1))
    inter = iw * ih
    union = aw * ah + bw * bh - inter
    return inter / union if union > 0 else 0.0


def clamp_box(box: Box) -> Box:
    x, y, w, h = box
    x1, y1 = min(max(x, 0.0), 1.0), min(max(y, 0.0), 1.0)
    x2, y2 = min(max(x + w, 0.0), 1.0), min(max(y + h, 0.0), 1.0)
    return [x1, y1, max(0.0, x2 - x1), max(0.0, y2 - y1)]


def box_to_pixels(box: Box, width: int, height: int) -> tuple[int, int, int, int]:
    x, y, w, h = clamp_box(box)
    x1, y1 = round(x * width), round(y * height)
    x2, y2 = round((x + w) * width), round((y + h) * height)
    return x1, y1, max(x1 + 1, x2), max(y1 + 1, y2)


def box_from_pixels(x1: float, y1: float, x2: float, y2: float, width: int, height: int) -> Box:
    return clamp_box([x1 / width, y1 / height, (x2 - x1) / width, (y2 - y1) / height])


def box_center(box: Box) -> tuple[float, float]:
    return box[0] + box[2] / 2, box[1] + box[3] / 2


# ── RLE ─────────────────────────────────────────────────────────────────────


def mask_to_rle(mask: np.ndarray) -> dict[str, Any]:
    """Encode a binary mask (h, w) as uncompressed column-major RLE."""
    binary = np.asarray(mask, dtype=np.uint8).reshape(mask.shape[0], mask.shape[1])
    flat = binary.flatten(order="F")
    if flat.size == 0:
        return {"size": [int(binary.shape[0]), int(binary.shape[1])], "counts": []}
    # Run boundaries: positions where the value changes.
    change = np.flatnonzero(np.diff(flat)) + 1
    starts = np.concatenate(([0], change))
    ends = np.concatenate((change, [flat.size]))
    counts = (ends - starts).tolist()
    if flat[0] == 1:
        counts = [0, *counts]  # RLE always starts with a zero-run
    return {"size": [int(binary.shape[0]), int(binary.shape[1])], "counts": counts}


def rle_to_mask(rle: dict[str, Any]) -> np.ndarray:
    h, w = int(rle["size"][0]), int(rle["size"][1])
    counts = rle.get("counts", [])
    flat = np.zeros(h * w, dtype=np.uint8)
    pos = 0
    value = 0
    for run in counts:
        run = int(run)
        if value:
            flat[pos : pos + run] = 1
        pos += run
        value ^= 1
    return flat.reshape((h, w), order="F")


def rle_area(rle: dict[str, Any]) -> int:
    counts = rle.get("counts", [])
    return int(sum(int(c) for c in counts[1::2]))


# ── Polygons ────────────────────────────────────────────────────────────────


def mask_to_polygon(mask: np.ndarray, max_points: int = 64) -> Polygon:
    """Largest external contour of the mask, smoothed and simplified, as normalized points.

    Masks come from a downscaled frame, so their edges are pixel staircases. A light blur
    before tracing and a moving average along the contour remove the steps without eating
    thin parts such as fins (see ``smooth_mask``).
    """
    binary = smooth_mask(mask)
    h, w = binary.shape[:2]
    contours, _ = cv2.findContours(binary, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    if not contours:
        return []
    contour = max(contours, key=cv2.contourArea)
    if len(contour) < 3:
        return []
    contour = _smooth_contour(contour.reshape(-1, 2).astype(np.float32))
    epsilon = 0.002 * cv2.arcLength(contour, True)
    simplified = cv2.approxPolyDP(contour, epsilon, True)
    # Increase tolerance until we are within the point budget.
    while len(simplified) > max_points:
        epsilon *= 1.5
        simplified = cv2.approxPolyDP(contour, epsilon, True)
    points = simplified.reshape(-1, 2).astype(np.float64)
    points[:, 0] = np.clip(points[:, 0] / max(w, 1), 0.0, 1.0)
    points[:, 1] = np.clip(points[:, 1] / max(h, 1), 0.0, 1.0)
    return [[round(float(x), 5), round(float(y), 5)] for x, y in points]


def smooth_mask(mask: np.ndarray) -> np.ndarray:
    """Binary mask with pixel noise and one-pixel notches removed (blur, re-threshold)."""
    binary = (np.asarray(mask) > 0).astype(np.uint8)
    area = int(binary.sum())
    if area < 64:
        return binary
    # Kernel grows with the object (about 3% of its size), from 3 to 9 px.
    k = int(np.clip(round(np.sqrt(area) * 0.03), 1, 4)) * 2 + 1
    blurred = cv2.GaussianBlur(binary.astype(np.float32), (k, k), 0)
    return (blurred >= 0.5).astype(np.uint8)


def _smooth_contour(points: np.ndarray, window: int = 5) -> np.ndarray:
    """Circular moving average along a closed contour (float32, shape (n, 1, 2))."""
    n = len(points)
    if n < window * 2:
        return points.reshape(-1, 1, 2)
    kernel = np.ones(window, dtype=np.float32) / window
    pad = window // 2
    out = np.empty_like(points)
    for d in range(2):
        wrapped = np.concatenate([points[-pad:, d], points[:, d], points[:pad, d]])
        out[:, d] = np.convolve(wrapped, kernel, mode="valid")
    return out.reshape(-1, 1, 2)


def polygon_to_mask(polygon: Polygon, height: int, width: int) -> np.ndarray:
    mask = np.zeros((height, width), dtype=np.uint8)
    if len(polygon) >= 3:
        pts = np.array([[round(x * width), round(y * height)] for x, y in polygon], dtype=np.int32)
        cv2.fillPoly(mask, [pts], 1)
    return mask


def mask_bbox(mask: np.ndarray) -> Box | None:
    ys, xs = np.nonzero(np.asarray(mask) > 0)
    if xs.size == 0:
        return None
    h, w = mask.shape[:2]
    return box_from_pixels(xs.min(), ys.min(), xs.max() + 1, ys.max() + 1, w, h)


def box_to_mask(box: Box, height: int, width: int) -> np.ndarray:
    mask = np.zeros((height, width), dtype=np.uint8)
    x1, y1, x2, y2 = box_to_pixels(box, width, height)
    mask[y1:y2, x1:x2] = 1
    return mask


def ellipse_mask(box: Box, height: int, width: int) -> np.ndarray:
    """Elliptical mask inscribed in a box (used by mock adapters)."""
    mask = np.zeros((height, width), dtype=np.uint8)
    x1, y1, x2, y2 = box_to_pixels(box, width, height)
    center = ((x1 + x2) // 2, (y1 + y2) // 2)
    axes = (max(1, (x2 - x1) // 2), max(1, (y2 - y1) // 2))
    cv2.ellipse(mask, center, axes, 0, 0, 360, 1, -1)
    return mask


# ── Shape descriptors ───────────────────────────────────────────────────────

SHAPE_DESCRIPTOR_VERSION = "hu-moments-v1"


def shape_descriptor(mask: np.ndarray) -> dict[str, Any]:
    """Scale/rotation-invariant contour descriptor for coral shape comparison.

    Returns log-scaled Hu moments plus a few normalized contour ratios. These are
    uncalibrated similarity features, not measurements.
    """
    binary = (np.asarray(mask) > 0).astype(np.uint8)
    contours, _ = cv2.findContours(binary, cv2.RETR_EXTERNAL, cv2.CHAIN_APPROX_NONE)
    if not contours:
        return {"version": SHAPE_DESCRIPTOR_VERSION, "hu": None, "features": None}
    contour = max(contours, key=cv2.contourArea)
    moments = cv2.moments(contour)
    hu = cv2.HuMoments(moments).flatten()
    hu_log = [float(-np.sign(v) * np.log10(abs(v))) if v != 0 else 0.0 for v in hu]
    area = float(cv2.contourArea(contour))
    perimeter = float(cv2.arcLength(contour, True))
    hull = cv2.convexHull(contour)
    hull_area = float(cv2.contourArea(hull)) or 1.0
    _x, _y, w, h = cv2.boundingRect(contour)
    circularity = 4 * np.pi * area / (perimeter**2) if perimeter > 0 else 0.0
    features = {
        "circularity": round(float(circularity), 5),
        "solidity": round(area / hull_area, 5),
        "aspect_ratio": round(w / h if h else 0.0, 5),
        "extent": round(area / (w * h) if w * h else 0.0, 5),
        "area_fraction": round(area / float(binary.size), 6),
    }
    return {
        "version": SHAPE_DESCRIPTOR_VERSION,
        "hu": [round(v, 5) for v in hu_log],
        "features": features,
    }


def shape_similarity(a: dict[str, Any] | None, b: dict[str, Any] | None) -> float | None:
    """Similarity in [0, 1] between two shape descriptors, or None if unavailable."""
    if not a or not b or not a.get("hu") or not b.get("hu"):
        return None
    hu_a = np.asarray(a["hu"], dtype=np.float64)
    hu_b = np.asarray(b["hu"], dtype=np.float64)
    # Hu distance (OpenCV CONTOURS_MATCH_I1 style on the log-scaled values).
    hu_dist = float(np.sum(np.abs(hu_a - hu_b)))
    fa, fb = a.get("features") or {}, b.get("features") or {}
    feat_keys = [
        k for k in ("circularity", "solidity", "aspect_ratio", "extent") if k in fa and k in fb
    ]
    feat_dist = float(np.mean([abs(fa[k] - fb[k]) for k in feat_keys])) if feat_keys else 0.0
    similarity = np.exp(-hu_dist / 4.0) * (1.0 - min(feat_dist, 1.0) * 0.5)
    return round(float(min(max(similarity, 0.0), 1.0)), 4)


def crop(frame: np.ndarray, box: Box, pad: float = 0.1) -> np.ndarray:
    """Crop a frame to a box with relative padding, clamped to the frame."""
    h, w = frame.shape[:2]
    x, y, bw, bh = box
    px, py = bw * pad, bh * pad
    x1, y1, x2, y2 = box_to_pixels([x - px, y - py, bw + 2 * px, bh + 2 * py], w, h)
    return frame[y1:y2, x1:x2]
