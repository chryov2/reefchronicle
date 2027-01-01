"""Detector checkpoints keep tracked outlines on the animal (analyze_video track stage)."""

from __future__ import annotations

import pytest

from reefchronicle_worker.adapters.base import Detection, Seed, TrackFrame
from reefchronicle_worker.jobs.analyze import (
    EncounterDraft,
    anchor_agreement,
    hide_disagreeing,
    hide_duplicates,
    hide_implausible_sizes,
    plausible_anchors,
    track_with_anchors,
)
from reefchronicle_worker.jobs.common import save_track_thumbnail

FISH = [0.2, 0.2, 0.2, 0.2]
ROCK = [0.7, 0.7, 0.2, 0.2]


def frame(t: float, box: list[float], visible: bool = True) -> TrackFrame:
    return TrackFrame(t, round(t * 25), box, [[0, 0], [1, 0], [1, 1]], None, 0.9, visible)


def drifting_tracker(drift_at: float, recover_at: float = 99, step: float = 0.2):
    """Follows the seed box, except on the rock in [drift_at, recover_at) unless seeded later."""
    calls: list[tuple[float, float]] = []

    def track_from(seed: Seed, until: float) -> list[TrackFrame]:
        calls.append((seed.t_s, until))
        out, t = [], seed.t_s
        while t <= until + 1e-6:
            on_fish = not (drift_at <= t < recover_at) or seed.t_s >= drift_at
            out.append(frame(round(t, 4), FISH if on_fish else ROCK))
            t += step
        return out

    return track_from, calls


def anchors_at(*times: float) -> list[Seed]:
    return [Seed(t_s=t, box=FISH, category="fish", score=0.8) for t in times]


def test_agreeing_track_is_not_restarted() -> None:
    track_from, calls = drifting_tracker(drift_at=99)
    frames, checks, reseeds = track_with_anchors(
        track_from, anchors_at(0, 1, 2, 3), 4.0, 0.15, 0.5, 4
    )
    assert calls == [(0, 4.0)] and reseeds == 0
    assert all(c["iou"] == 1.0 for c in checks)
    assert all(f.visible for f in frames)


def test_drift_restarts_from_the_detection() -> None:
    track_from, calls = drifting_tracker(drift_at=1.5)
    frames, checks, reseeds = track_with_anchors(
        track_from, anchors_at(0, 1, 2, 3), 4.0, 0.15, 0.5, 4
    )
    assert calls == [(0, 4.0), (2, 4.0)] and reseeds == 1
    assert all(c["iou"] == 1.0 for c in checks)
    # Frames between 1.5 s and the restart still sit on the rock; no check covers them.
    assert [f.t_s for f in frames] == sorted(f.t_s for f in frames)
    assert all(f.box == FISH for f in frames if f.t_s >= 2)


def test_restart_only_covers_the_bad_stretch() -> None:
    track_from, calls = drifting_tracker(drift_at=1.5, recover_at=2.5)
    frames, checks, reseeds = track_with_anchors(
        track_from, anchors_at(0, 1, 2, 3), 4.0, 0.15, 0.5, 4
    )
    # Re-tracked from the 2 s detection only up to 3 s, where the first pass was right again.
    assert calls == [(0, 4.0), (2, 3)] and reseeds == 1
    assert all(c["iou"] == 1.0 for c in checks)
    times = [f.t_s for f in frames]
    assert times == sorted(times) and len(times) == len(set(times))


def test_stretches_that_still_disagree_are_hidden() -> None:
    track_from, calls = drifting_tracker(drift_at=1.5)
    frames, checks, reseeds = track_with_anchors(
        track_from, anchors_at(0, 1, 2, 3), 4.0, 0.15, 0.5, 0
    )
    assert calls == [(0, 4.0)] and reseeds == 0
    assert [c["iou"] for c in checks] == [1.0, 1.0, 0.0, 0.0]
    assert all(not f.visible for f in frames if f.t_s >= 2 - 1e-6)
    assert all(f.visible for f in frames if f.t_s < 2 - 1e-6)


def test_lost_track_counts_as_disagreement() -> None:
    frames = [frame(0, FISH), frame(0.2, FISH, visible=False)]
    assert anchor_agreement(frames, anchors_at(0.2)[0], 0.15) == 0.0
    assert anchor_agreement(frames, anchors_at(1.0)[0], 0.15) == 0.0  # no frame near 1 s


def test_hidden_until_next_passing_check() -> None:
    frames = [frame(t / 2, FISH) for t in range(8)]
    checks = [{"t_s": 0, "iou": 0.9}, {"t_s": 1, "iou": 0.1}, {"t_s": 2, "iou": 0.8}]
    hidden = [f.t_s for f in hide_disagreeing(frames, checks, 0.5) if not f.visible]
    assert hidden == [1.0, 1.5]


def test_encounters_carry_their_detections_as_anchors() -> None:
    dets = [Detection(t, round(t * 25), "fish", FISH, 0.7, (405, 720)) for t in (0.0, 1.0, 2.0)]
    d = EncounterDraft("e1", "fish", dets).to_dict()
    assert [a["t_s"] for a in d["anchors"]] == [0.0, 1.0, 2.0]
    assert d["anchors"][0]["box"] == FISH


def test_reverse_tracking_starts_at_the_seed_frame(short_video: str) -> None:
    """Backward passes see the seed's own frame first, not the start of the range."""
    from reefchronicle_worker.adapters.mock import MockTracker
    from reefchronicle_worker.video import frames_for_tracking

    times = [f.t_s for f in frames_for_tracking(short_video, 0.0, 1.0, 160, 5, reverse=True)]
    assert times == sorted(times, reverse=True)
    assert times[0] == pytest.approx(1.0, abs=0.25)

    seed = Seed(t_s=1.0, box=FISH, category="fish", score=0.9)
    frames = MockTracker().track(
        short_video, seed, 0.0, 1.0, max_side=160, chunk_frames=48, frame_step=5, reverse=True
    )
    assert frames and [f.t_s for f in frames] == sorted(f.t_s for f in frames)


def test_implausible_detections_are_not_checkpoints() -> None:
    school = [0.02, 0.08, 0.68, 0.45]  # a distant school boxed as one "fish"
    speck = [0.12, 0.26, 0.01, 0.02]
    anchors = [
        *anchors_at(0, 2, 3, 4),
        Seed(t_s=1, box=school, category="fish"),
        Seed(t_s=5, box=speck, category="fish"),
    ]
    kept, (lo, hi) = plausible_anchors(sorted(anchors, key=lambda a: a.t_s))
    assert [a.t_s for a in kept] == [0, 2, 3, 4]
    assert lo < 0.04 < hi
    frames = [frame(0, FISH), frame(0.2, school), frame(0.4, speck)]
    assert [f.visible for f in hide_implausible_sizes(frames, (lo, hi))] == [True, False, False]


def test_a_detection_of_a_neighbouring_animal_does_not_restart_the_track() -> None:
    # Grouping chained a neighbour into this encounter from t=2; the outline stays on the
    # first fish, which the detector also found at t=2 and t=3.
    neighbour = [0.5, 0.2, 0.2, 0.2]
    track_from, calls = drifting_tracker(drift_at=99)
    anchors = [*anchors_at(0, 1), *(Seed(t_s=t, box=neighbour, category="fish") for t in (2, 3))]
    others = anchors_at(2, 3)
    frames, checks, reseeds = track_with_anchors(
        track_from, anchors, 4.0, 0.15, 0.5, 4, others=others
    )
    assert calls == [(0, 4.0)] and reseeds == 0
    assert [c.get("other_animal", False) for c in checks] == [False, False, True, True]
    assert all(f.visible for f in frames)


def test_drift_onto_background_still_restarts_with_other_detections_around() -> None:
    track_from, calls = drifting_tracker(drift_at=1.5)
    elsewhere = [Seed(t_s=2, box=[0.5, 0.5, 0.1, 0.1], category="fish")]
    _, _, reseeds = track_with_anchors(
        track_from, anchors_at(0, 1, 2, 3), 4.0, 0.15, 0.5, 4, others=elsewhere
    )
    assert calls == [(0, 4.0), (2, 4.0)] and reseeds == 1


def test_a_second_outline_of_the_same_animal_is_hidden() -> None:
    taken = [(0.0, FISH), (0.2, FISH)]
    frames = [frame(0, FISH), frame(0.2, [0.21, 0.2, 0.2, 0.2]), frame(0.4, FISH), frame(0, ROCK)]
    assert [f.visible for f in hide_duplicates(frames, taken, 0.1)] == [False, False, True, True]


def test_a_sighting_with_every_frame_hidden_still_gets_a_picture(tmp_path, short_video):
    class Ctx:
        def path(self, *parts: str):
            out = tmp_path.joinpath(*parts)
            out.parent.mkdir(parents=True, exist_ok=True)
            return out

    hidden = [frame(0.2, FISH, visible=False)]
    assert save_track_thumbnail(Ctx(), short_video, "t1", hidden, 640) is None
    thumb = save_track_thumbnail(Ctx(), short_video, "t2", hidden, 640, fallback=(0.2, FISH))
    assert thumb and (tmp_path / "tracks" / "t2.thumb.jpg").stat().st_size > 0
