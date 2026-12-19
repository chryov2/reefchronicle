import itertools

import pytest

from reefchronicle_worker import video
from reefchronicle_worker.adapters.mock import MockDetector
from tests.synthetic import DEFAULT_ACTORS, expected_box


def test_probe_reports_dimensions_and_duration(synthetic_video):
    info = video.probe(synthetic_video)
    assert (info.width, info.height) == (640, 360)
    assert 5.5 <= info.duration_s <= 6.5
    assert info.nominal_fps == pytest.approx(24.0, abs=0.5)
    with pytest.raises(video.VideoError):
        video.probe("/nonexistent.mp4")


def test_sampling_uses_presentation_time_not_frame_count(synthetic_video):
    frames = list(video.iter_sampled_frames(synthetic_video, sample_fps=2.0))
    ts = [f.t_s for f in frames]
    assert 11 <= len(frames) <= 13
    assert ts == sorted(ts)
    gaps = [b - a for a, b in itertools.pairwise(ts)]
    assert all(0.45 <= g <= 0.6 for g in gaps), gaps
    assert frames[0].image.shape == (360, 640, 3)
    # Window + downscale
    window = list(
        video.iter_sampled_frames(synthetic_video, 4.0, start_s=2.0, end_s=3.0, max_side=320)
    )
    assert all(2.0 <= f.t_s <= 3.05 for f in window)
    assert window[0].image.shape[1] == 320


def test_frames_between_and_frame_at(synthetic_video):
    frames = list(video.iter_frames_between(synthetic_video, 1.0, 1.5))
    assert 11 <= len(frames) <= 14
    assert all(0.95 <= f.t_s <= 1.55 for f in frames)
    stepped = list(video.iter_frames_between(synthetic_video, 1.0, 1.5, step=3))
    assert len(stepped) <= len(frames) // 3 + 1
    f = video.frame_at(synthetic_video, 2.5)
    assert abs(f.t_s - 2.5) < 0.1


def test_mock_detector_finds_the_turtle_where_it_should_be(synthetic_video):
    frame = video.frame_at(synthetic_video, 3.0)
    dets = MockDetector().detect(
        frame.image, ["turtle", "shark", "coral"], frame.t_s, frame.frame_index
    )
    turtle = DEFAULT_ACTORS[0]
    exp = expected_box(turtle, frame.t_s)
    turtles = [d for d in dets if d.category == "turtle"]
    assert turtles, dets
    box = turtles[0].box
    assert abs(box[0] - exp[0]) < 0.03 and abs(box[1] - exp[1]) < 0.03
    assert abs(box[2] - exp[2]) < 0.03 and abs(box[3] - exp[3]) < 0.03
    assert {d.category for d in dets} >= {"turtle", "shark", "coral"}
