"""Real-model tests. Opt in with REEFCHRONICLE_ML_TESTS=1 (needs `uv sync --extra ml`,
installed weights and fixtures/real/*.mp4). Never run in CI."""

from __future__ import annotations

import json
import os
from pathlib import Path

import pytest

from reefchronicle_worker import hardware, models

pytestmark = pytest.mark.ml

FIXTURES = Path(__file__).resolve().parents[1] / "fixtures" / "real"
REAL = FIXTURES / "titan_triggerfish_chesterfield.mp4"
REQUIRED = ("owlv2-base", "sam2.1-hiera-tiny", "dinov2-small", "bioclip-2")


def _ready() -> str | None:
    if os.environ.get("REEFCHRONICLE_ML_TESTS") != "1":
        return "set REEFCHRONICLE_ML_TESTS=1 to run real-model tests"
    if not hardware.ml_available():
        return "PyTorch not installed (uv sync --extra ml)"
    models.configure_environment()
    missing = [m for m in REQUIRED if not models.get(m).installed()]
    if missing:
        return f"models not installed: {missing}"
    if not REAL.exists():
        return "fixtures/real clip missing (scripts/fetch_real_fixtures.py)"
    return None


@pytest.fixture(scope="module")
def real_env():
    reason = _ready()
    if reason:
        pytest.skip(reason)
    return {k: v for k, v in os.environ.items() if not k.startswith("REEFCHRONICLE_ADAPTER_")}


@pytest.fixture
def real_worker(real_env):
    from tests.conftest import WorkerProcess

    w = WorkerProcess(real_env)
    yield w
    w.close()


def test_real_pipeline_on_reef_footage(real_worker, tmp_path):
    ws = tmp_path / "ws"
    ws.mkdir()
    reply = real_worker.call(
        "job.start",
        {
            "kind": "analyze_video",
            "job_id": "real-1",
            "workspace_dir": str(ws),
            "params": {
                "video_path": str(REAL),
                "categories": ["fish", "shark", "turtle", "hard coral", "soft coral"],
                "sample_fps": 1,
                "start_s": 0,
                "end_s": 8,
                "max_tracks": 2,
                "max_track_duration_s": 4,
                "track_fps": 3,
            },
        },
    )
    assert reply["type"] == "result"
    health = real_worker.call("health")["result"]
    assert health["mock"] is False
    terminal = real_worker.wait_terminal("real-1", timeout=900)
    assert terminal["event"] == "job.finished", terminal
    result = terminal["data"]["result"]
    assert result["mock"] is False
    assert result["detection_count"] > 0 and result["encounter_count"] >= 1
    prov = result["provenance"]
    assert prov["detector"]["id"] in {"owlv2", "grounding-dino"}
    assert prov["detector"]["mock"] is False
    assert prov["tracker"]["id"] == "sam2-video"
    assert prov["taxonomy_classifier"]["id"] == "bioclip-2"
    analysis = json.loads((ws / "analysis.json").read_text())
    enc = analysis["encounters"][0]
    track = json.loads(Path(enc["track"]["path"]).read_text())
    visible = [f for f in track["frames"] if f["visible"]]
    assert visible and visible[0]["rle"] and len(visible[0]["polygon"]) >= 3
    ident = enc["identification"]
    assert ident["calibrated"] is False and ident["verification_state"] == "AI_UNVERIFIED"
    assert ident["ranks"]["kingdom"]["name"] == "Animalia"
    assert Path(enc["embedding_path"]).exists()
    print("timings", analysis["timings"], "device", prov["detector"]["device"])


def test_real_segment_point_and_cpu_fallback_flag(real_worker, tmp_path):
    ws = tmp_path / "seg"
    ws.mkdir()
    real_worker.call(
        "job.start",
        {
            "kind": "segment_point",
            "job_id": "seg-1",
            "workspace_dir": str(ws),
            "params": {"video_path": str(REAL), "t_s": 3.0, "point": [0.25, 0.73]},
        },
    )
    terminal = real_worker.wait_terminal("seg-1", timeout=300)
    assert terminal["event"] == "job.finished", terminal
    seg = json.loads((ws / "segment.json").read_text())
    assert seg["mock"] is False and seg["score"] > 0.5
    assert seg["provenance"]["segmenter"]["id"] == "sam2"
    assert seg["provenance"]["segmenter"]["device"] in {"mps", "cuda", "cpu"}
