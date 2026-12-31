"""Job lifecycle through a real worker subprocess with mock adapters."""

from __future__ import annotations

import json
import time
from pathlib import Path

import numpy as np
import pytest

from reefchronicle_worker.adapters.base import Detection, TrackFrame
from reefchronicle_worker.jobs.analyze import Settings, _detect, group_detections
from reefchronicle_worker.jobs.common import MAX_CROP_SIDE, crops_for
from tests.synthetic import make_synthetic_video


def start(
    worker, kind, workspace: Path, params: dict, job_id: str = "job-1", resume: bool = False
) -> dict:
    workspace.mkdir(parents=True, exist_ok=True)
    reply = worker.call(
        "job.start",
        {
            "kind": kind,
            "job_id": job_id,
            "workspace_dir": str(workspace),
            "params": params,
            "resume": resume,
        },
    )
    assert reply["type"] == "result", reply
    assert reply["result"]["status"] == "queued"
    return reply


MOCK = {
    "detector": "mock",
    "segmenter": "mock",
    "tracker": "mock",
    "classifier": "mock",
    "embedder": "mock",
}


def test_analyze_video_lifecycle_events_and_artifacts(worker, synthetic_video, tmp_path):
    ws = tmp_path / "ws"
    start(worker, "analyze_video", ws, {"video_path": synthetic_video, "sample_fps": 2, **MOCK})
    terminal = worker.wait_terminal("job-1")
    assert terminal["event"] == "job.finished", terminal
    result = terminal["data"]["result"]
    assert result["mock"] is True
    assert result["encounter_count"] >= 2
    names = [e["event"] for e in worker.events("job-1")]
    assert names[0] == "job.started"
    assert "job.progress" in names and "job.checkpoint" in names and "job.partial" in names
    # Checkpoint is removed after success; artifacts remain.
    assert not (ws / "checkpoint.json").exists()
    analysis = json.loads((ws / "analysis.json").read_text())
    assert analysis["mock"] is True and analysis["demonstration_data"] is True
    assert analysis["provenance"]["detector"]["mock"] is True
    categories = {e["category"] for e in analysis["encounters"]}
    assert "turtle" in categories
    for enc in analysis["encounters"]:
        track = json.loads(Path(enc["track"]["path"]).read_text())
        assert track["frames"] and track["mock"] is True
        visible = [f for f in track["frames"] if f["visible"]]
        assert visible and visible[0]["rle"]["size"] and len(visible[0]["polygon"]) >= 3
        # Timestamps are presentation times, monotonic.
        ts = [f["t_s"] for f in track["frames"]]
        assert ts == sorted(ts)
        ident = enc["identification"]
        assert ident["verification_state"] == "AI_UNVERIFIED"
        assert ident["calibrated"] is False and ident["display_name"]
        assert Path(enc["embedding_path"]).exists()
        assert np.load(enc["embedding_path"]).shape == (64,)
    # Condition suggestions only for hard-coral tracks; the orange coral is not "bleached".
    for enc in analysis["encounters"]:
        cond = enc.get("condition")
        if "coral" in enc["category"] and "soft" not in enc["category"]:
            assert cond["verification_state"] == "AI_UNVERIFIED" and cond["mock"] is True
            assert cond["flags"]["possible_bleaching"]["flag"] is False
        else:
            assert cond is None
    assert analysis["provenance"]["condition_assessor"]["mock"] is True
    # Turtle track should follow the moving ellipse left→right.
    turtle = next(e for e in analysis["encounters"] if e["category"] == "turtle")
    track = json.loads(Path(turtle["track"]["path"]).read_text())
    vis = [f for f in track["frames"] if f["visible"]]
    assert vis[-1]["bbox"][0] > vis[0]["bbox"][0] + 0.2
    status = worker.call("job.status", {"job_id": "job-1"})["result"]
    assert status["status"] == "finished" and status["progress"] == 1.0
    assert worker.call("job.list")["result"]["jobs"][0]["job_id"] == "job-1"


def test_cancel_mid_job_writes_checkpoint_and_resume_finishes(worker, synthetic_video, tmp_path):
    ws = tmp_path / "ws"
    # Dense sampling makes detection slow enough to cancel during it.
    start(
        worker,
        "analyze_video",
        ws,
        {"video_path": synthetic_video, "sample_fps": 24, **MOCK},
        job_id="job-c",
    )
    worker.wait(
        lambda m: (
            m["type"] == "event"
            and m.get("job_id") == "job-c"
            and m["event"] == "job.progress"
            and m["data"]["stage"] == "detect"
        )
    )
    reply = worker.call("job.cancel", {"job_id": "job-c"})["result"]
    assert reply["status"] in {"cancelling", "cancelled"}
    terminal = worker.wait_terminal("job-c")
    assert terminal["event"] == "job.cancelled", terminal
    assert (ws / "checkpoint.json").exists()
    checkpoint = json.loads((ws / "checkpoint.json").read_text())
    assert checkpoint["kind"] == "analyze_video"
    assert worker.call("job.status", {"job_id": "job-c"})["result"]["status"] == "cancelled"

    # Resume: must continue (not restart) and finish.
    since = worker.cursor()
    start(
        worker,
        "analyze_video",
        ws,
        {"video_path": synthetic_video, "sample_fps": 24, **MOCK},
        job_id="job-c",
        resume=True,
    )
    terminal = worker.wait_terminal("job-c", timeout=180, since=since)
    assert terminal["event"] == "job.finished", terminal
    assert any("resumed from stage" in n for n in terminal["data"]["result"].get("notes", []))
    assert (ws / "analysis.json").exists()


def test_resume_after_track_stage_skips_tracking(worker, synthetic_video, tmp_path):
    ws = tmp_path / "ws"
    start(
        worker,
        "analyze_video",
        ws,
        {"video_path": synthetic_video, "sample_fps": 2, **MOCK},
        job_id="job-r",
    )
    assert worker.wait_terminal("job-r")["event"] == "job.finished"
    # Fabricate an interruption after tracking: restore a checkpoint at the describe stage.
    analysis = json.loads((ws / "analysis.json").read_text())
    tracks = {e["encounter_id"]: e["track"] for e in analysis["encounters"]}
    checkpoint = {
        "job_id": "job-r",
        "kind": "analyze_video",
        "stage": "describe",
        "saved_at": "x",
        "data": {
            "video": analysis["video"],
            "detect_done": True,
            "encounters": [
                {
                    k: v
                    for k, v in e.items()
                    if k not in {"track", "identification", "embedding_path", "shape"}
                }
                for e in analysis["encounters"]
            ],
            "tracks": tracks,
            "described": {},
        },
    }
    (ws / "checkpoint.json").write_text(json.dumps(checkpoint))
    for e in analysis["encounters"]:
        Path(e["embedding_path"]).unlink()
    start(
        worker,
        "analyze_video",
        ws,
        {"video_path": synthetic_video, "sample_fps": 2, **MOCK},
        job_id="job-r2",
        resume=True,
    )
    terminal = worker.wait_terminal("job-r2")
    assert terminal["event"] == "job.finished"
    stages = {e["data"]["stage"] for e in worker.events("job-r2", "job.progress")}
    assert "describe" in stages and "track" not in stages and "detect" not in stages
    assert all(
        Path(e["embedding_path"]).exists()
        for e in json.loads((ws / "analysis.json").read_text())["encounters"]
    )


def test_segment_point_and_track_object(worker, synthetic_video, tmp_path):
    ws = tmp_path / "seg"
    # The green turtle is near (0.12 + 0.11 t, 0.45 + 0.02 t) at t=2 → (0.34, 0.49).
    start(
        worker,
        "segment_point",
        ws,
        {"video_path": synthetic_video, "t_s": 2.0, "point": [0.34, 0.49], "segmenter": "mock"},
        job_id="seg",
    )
    terminal = worker.wait_terminal("seg")
    assert terminal["event"] == "job.finished", terminal
    seg = json.loads((ws / "segment.json").read_text())
    assert seg["mock"] is True and seg["score"] > 0.5
    x, y, w, h = seg["box"]
    assert x < 0.34 < x + w and y < 0.49 < y + h
    assert len(seg["polygon"]) >= 3 and seg["shape"]["hu"]

    ws2 = tmp_path / "trk"
    start(
        worker,
        "track_object",
        ws2,
        {
            "video_path": synthetic_video,
            "seed": {"t_s": 2.0, "point": [0.34, 0.49], "category": "turtle"},
            "start_s": 1.0,
            "end_s": 4.0,
            "tracker": "mock",
            "segmenter": "mock",
        },
        job_id="trk",
    )
    terminal = worker.wait_terminal("trk")
    assert terminal["event"] == "job.finished", terminal
    res = terminal["data"]["result"]
    assert res["start_s"] <= 1.2 and res["end_s"] >= 3.8 and res["frame_count"] > 10
    track = json.loads(Path(res["track_path"]).read_text())
    assert track["origin"] == "MANUAL" and track["category"] == "turtle"
    assert Path(res["thumbnail_path"]).exists()


def test_classify_and_embed_existing_track(worker, synthetic_video, tmp_path):
    ws = tmp_path / "trk"
    start(
        worker,
        "track_object",
        ws,
        {
            "video_path": synthetic_video,
            "seed": {"t_s": 2.0, "box": [0.27, 0.44, 0.14, 0.1], "category": "turtle"},
            "start_s": 1.5,
            "end_s": 3.0,
            "tracker": "mock",
            "segmenter": "mock",
        },
        job_id="t",
    )
    track_path = worker.wait_terminal("t")["data"]["result"]["track_path"]
    start(
        worker,
        "classify_track",
        tmp_path / "cls",
        {"video_path": synthetic_video, "track_path": track_path, "classifier": "mock"},
        job_id="cls",
    )
    cls = worker.wait_terminal("cls")
    assert cls["event"] == "job.finished", cls
    ident = json.loads(Path(cls["data"]["result"]["identification_path"]).read_text())
    assert ident["mock"] is True and ident["ranks"]["kingdom"]["name"] == "Animalia"
    assert ident["frames_used"]
    start(
        worker,
        "embed_track",
        tmp_path / "emb",
        {"video_path": synthetic_video, "track_path": track_path, "embedder": "mock"},
        job_id="emb",
    )
    emb = worker.wait_terminal("emb")
    assert emb["event"] == "job.finished", emb
    assert emb["data"]["result"]["dim"] == 64


def test_match_candidates_job(worker, tmp_path):
    e1, e2 = tmp_path / "e1.npy", tmp_path / "e2.npy"
    np.save(e1, np.array([1.0, 0.0, 0.0], np.float32))
    np.save(e2, np.array([0.0, 1.0, 0.0], np.float32))
    params = {
        "method": "COMBINED",
        "query": {
            "embedding_path": str(e1),
            "taxon": {"genus": "Acropora"},
            "plot_id": "P03",
            "depth_m": 10,
        },
        "candidates": [
            {
                "entity_id": "a",
                "code": "COR-0001",
                "embedding_paths": [str(e1)],
                "taxon": {"genus": "Acropora"},
                "plot_id": "P03",
                "depth_m": 11,
            },
            {
                "entity_id": "b",
                "code": "COR-0002",
                "embedding_paths": [str(e2)],
                "taxon": {"genus": "Porites"},
                "plot_id": "P09",
                "depth_m": 25,
            },
        ],
    }
    start(worker, "match_candidates", tmp_path / "m", params, job_id="m")
    terminal = worker.wait_terminal("m")
    assert terminal["event"] == "job.finished", terminal
    matches = json.loads((tmp_path / "m" / "matches.json").read_text())
    assert matches["status"] == "UNVERIFIED"
    assert [c["entity_id"] for c in matches["candidates"]] == ["a", "b"]
    assert matches["candidates"][0]["overall_score"] > matches["candidates"][1]["overall_score"]
    assert matches["candidates"][0]["components"]["plot"] == 1.0


def test_errors_are_structured(worker, tmp_path):
    bad = worker.call(
        "job.start", {"kind": "nope", "job_id": "x", "workspace_dir": str(tmp_path), "params": {}}
    )
    assert bad["type"] == "error" and bad["error"]["code"] == "invalid_params"
    assert worker.call("job.status", {"job_id": "missing"})["error"]["code"] == "unknown_job"
    assert worker.call("job.cancel", {"job_id": "missing"})["error"]["code"] == "unknown_job"
    (tmp_path / "ws").mkdir()
    start(
        worker,
        "analyze_video",
        tmp_path / "ws",
        {"video_path": "/nonexistent.mp4", **MOCK},
        job_id="bad",
    )
    terminal = worker.wait_terminal("bad")
    assert terminal["event"] == "job.failed"
    assert terminal["data"]["error"]["code"] == "invalid_params"
    assert terminal["data"]["error"]["retryable"] is False
    assert worker.call("job.status", {"job_id": "bad"})["result"]["status"] == "failed"


def test_duplicate_running_job_is_busy(worker, synthetic_video, tmp_path):
    ws = tmp_path / "ws"
    start(
        worker,
        "analyze_video",
        ws,
        {"video_path": synthetic_video, "sample_fps": 24, **MOCK},
        job_id="dup",
    )
    again = worker.call(
        "job.start",
        {
            "kind": "analyze_video",
            "job_id": "dup",
            "workspace_dir": str(ws),
            "params": {"video_path": synthetic_video, **MOCK},
        },
    )
    assert again["type"] == "error" and again["error"]["code"] == "job_busy"
    worker.call("job.cancel", {"job_id": "dup"})
    worker.wait_terminal("dup")


def test_group_detections_merges_continuity_and_splits_categories():
    def det(t, x, cat="fish", score=0.8):
        return Detection(t, int(t * 24), cat, [x, 0.4, 0.1, 0.1], score, (360, 640))

    dets = [det(0.0, 0.10), det(0.5, 0.15), det(1.0, 0.20), det(1.5, 0.25)]  # moving fish
    dets += [
        det(0.0, 0.70, "coral"),
        det(0.5, 0.70, "coral"),
        det(1.0, 0.70, "coral"),
    ]  # static coral
    dets += [det(8.0, 0.10)]  # same place much later → a new encounter (gap > max_gap)
    dets += [det(3.0, 0.90, "turtle", 0.9)]  # single detection → dropped (min 2)
    groups = group_detections(dets, max_gap_s=3.0, iou_threshold=0.2, min_detections=2)
    cats = sorted((g.category, len(g.detections)) for g in groups)
    assert cats == [("coral", 3), ("fish", 4)]
    # Lowering min_detections keeps the lone turtle and the late fish.
    groups = group_detections(dets, max_gap_s=3.0, iou_threshold=0.2, min_detections=1)
    assert sorted(g.category for g in groups) == ["coral", "fish", "fish", "turtle"]
    assert all(g.end_s >= g.start_s for g in groups)
    time.sleep(0)  # keep import used on fast paths


def test_group_detections_reports_nothing_found_unless_demo():
    """Isolated weak detections are noise in a real run; only a demonstration may keep them."""
    dets = [
        Detection(float(t * 10), t * 240, "fish", [0.1 * t, 0.4, 0.1, 0.1], 0.32, (360, 640))
        for t in range(5)
    ]
    assert group_detections(dets, max_gap_s=3.0, iou_threshold=0.2, min_detections=2) == []
    demo = group_detections(
        dets, max_gap_s=3.0, iou_threshold=0.2, min_detections=2, keep_strongest=True
    )
    assert len(demo) == 3


class _StubContext:
    """The parts of JobContext that detection uses; keeps the last checkpoint like a real job."""

    def __init__(self) -> None:
        self.saved: dict = {}

    def stage(self, *args) -> None: ...

    def progress(self, *args, **kwargs) -> None: ...

    def check_cancelled(self) -> None: ...

    def checkpoint(self, stage: str, state: dict) -> None:
        self.saved = json.loads(json.dumps(state))


class _KilledError(Exception):
    pass


class _OnePerFrame:
    """One detection per frame; optionally dies like a killed process, without a checkpoint."""

    def __init__(self, die_after: int | None = None) -> None:
        self.calls = 0
        self.die_after = die_after

    def detect(self, image, categories, t_s, frame_index, threshold):
        if self.die_after is not None and self.calls >= self.die_after:
            raise _KilledError
        self.calls += 1
        return [Detection(t_s, frame_index, "fish", [0.4, 0.4, 0.1, 0.1], 0.9, image.shape[:2])]


def test_detection_resumed_after_a_hard_kill_counts_each_frame_once(synthetic_video, tmp_path):
    settings = Settings.from_params({"video_path": synthetic_video, "sample_fps": 10})
    whole = _detect(_StubContext(), settings, _OnePerFrame(), tmp_path / "a.jsonl", {}, 6.0)

    ctx, path = _StubContext(), tmp_path / "b.jsonl"
    with pytest.raises(_KilledError):
        _detect(ctx, settings, _OnePerFrame(die_after=35), path, {}, 6.0)
    # A kill can also cut the last line short.
    with path.open("a", encoding="utf-8") as fh:
        fh.write('{"t_s": 3.5, "frame_in')
    resumed = _detect(ctx, settings, _OnePerFrame(), path, ctx.saved, 6.0)

    times = [round(d.t_s, 3) for d in resumed]
    assert times == [round(d.t_s, 3) for d in whole]
    # The file on disk is what a later stage reads, so it must agree.
    assert [round(json.loads(x)["t_s"], 3) for x in path.read_text().splitlines()] == times


def test_naming_crops_come_from_the_original_resolution(tmp_path):
    video = make_synthetic_video(tmp_path / "4k.mp4", duration_s=0.5, fps=8.0, size=(3840, 2160))
    small = TrackFrame(0.0, 0, [0.4, 0.4, 0.09, 0.09], [], None, 0.9, True)
    huge = TrackFrame(0.0, 0, [0.0, 0.0, 1.0, 1.0], [], None, 0.9, True)
    (small_crop, huge_crop), used = crops_for(video, [small, huge])
    assert used == [0.0, 0.0]
    # 9% of 3840 px plus 15% padding each side; the 720 px analysis frame gave about 85 px.
    assert small_crop.shape[1] > 400
    # A close-up fills the frame: bounded, so a few crops cannot use up memory.
    assert max(huge_crop.shape[:2]) == MAX_CROP_SIDE
