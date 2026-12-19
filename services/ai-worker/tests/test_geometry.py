import numpy as np
import pytest

from reefchronicle_worker import geometry


def _blob(h=40, w=60):
    mask = np.zeros((h, w), dtype=np.uint8)
    mask[10:30, 15:45] = 1
    return mask


def test_rle_round_trip_and_area():
    mask = _blob()
    rle = geometry.mask_to_rle(mask)
    assert rle["size"] == [40, 60]
    assert rle["counts"][0] >= 0  # starts with a zero run
    assert geometry.rle_area(rle) == int(mask.sum())
    assert np.array_equal(geometry.rle_to_mask(rle), mask)


def test_rle_handles_mask_starting_with_one_and_empty():
    mask = np.ones((3, 3), dtype=np.uint8)
    rle = geometry.mask_to_rle(mask)
    assert rle["counts"][0] == 0
    assert np.array_equal(geometry.rle_to_mask(rle), mask)
    empty = geometry.mask_to_rle(np.zeros((2, 2), dtype=np.uint8))
    assert geometry.rle_area(empty) == 0
    assert geometry.rle_to_mask(empty).sum() == 0


def test_polygon_round_trip_covers_blob():
    mask = _blob()
    poly = geometry.mask_to_polygon(mask, max_points=16)
    assert 3 <= len(poly) <= 16
    assert all(0.0 <= x <= 1.0 and 0.0 <= y <= 1.0 for x, y in poly)
    back = geometry.polygon_to_mask(poly, 40, 60)
    inter = np.logical_and(back, mask).sum()
    union = np.logical_or(back, mask).sum()
    assert inter / union > 0.8


def test_box_helpers():
    assert geometry.box_iou([0, 0, 1, 1], [0, 0, 1, 1]) == pytest.approx(1.0)
    assert geometry.box_iou([0, 0, 0.5, 0.5], [0.5, 0.5, 0.5, 0.5]) == 0.0
    assert geometry.clamp_box([-0.1, 0.2, 0.5, 1.0]) == pytest.approx([0.0, 0.2, 0.4, 0.8])
    x1, y1, x2, y2 = geometry.box_to_pixels([0.25, 0.5, 0.5, 0.25], 100, 100)
    assert (x1, y1, x2, y2) == (25, 50, 75, 75)
    assert geometry.mask_bbox(_blob()) == pytest.approx([0.25, 0.25, 0.5, 0.5])


def test_shape_descriptor_is_scale_invariant_and_discriminative():
    small = np.zeros((50, 50), np.uint8)
    small[10:40, 20:30] = 1  # tall rectangle
    big = np.zeros((200, 200), np.uint8)
    big[40:160, 80:120] = 1  # same rectangle, 4x
    circle = geometry.ellipse_mask([0.2, 0.2, 0.6, 0.6], 100, 100)
    d_small, d_big, d_circle = (geometry.shape_descriptor(m) for m in (small, big, circle))
    same = geometry.shape_similarity(d_small, d_big)
    different = geometry.shape_similarity(d_small, d_circle)
    assert same is not None and different is not None
    assert same > 0.85
    assert same > different
    assert geometry.shape_similarity(d_small, None) is None
    assert geometry.shape_descriptor(np.zeros((5, 5), np.uint8))["hu"] is None


def test_crop_with_padding_stays_inside_frame():
    frame = np.zeros((100, 200, 3), np.uint8)
    crop = geometry.crop(frame, [0.9, 0.9, 0.2, 0.2], pad=0.5)
    assert crop.shape[0] > 0 and crop.shape[1] > 0
    assert crop.shape[0] <= 100 and crop.shape[1] <= 200
