import io
import json
import subprocess
import sys

from reefchronicle_worker.server import serve


def run(*lines: str) -> tuple[int, list[dict]]:
    stdout = io.StringIO()
    code = serve(io.StringIO("".join(f"{line}\n" for line in lines)), stdout)
    return code, [json.loads(line) for line in stdout.getvalue().splitlines()]


def test_health_reports_capabilities_and_mock_state(mock_env):
    code, [response] = run('{"v":1,"id":"h","method":"health"}')
    assert code == 0
    assert response["id"] == "h"
    assert response["type"] == "result"
    result = response["result"]
    assert result["status"] == "ok"
    assert result["protocol_version"] == 1
    assert result["mock"] is True  # forced mock adapters
    assert {"jobs", "events", "cancel", "resume"} <= set(result["capabilities"])
    assert "analyze_video" in result["job_kinds"]


def test_unknown_method_and_bad_version_return_errors_and_keep_serving(mock_env):
    _, responses = run(
        '{"v":1,"id":"a","method":"detect"}',
        '{"v":9,"id":"b","method":"health"}',
        "",
        '{"v":1,"id":"c","method":"health"}',
        '{"v":1,"id":"d","method":"job.status","params":{}}',
    )
    assert [(r["id"], r["type"]) for r in responses] == [
        ("a", "error"),
        ("b", "error"),
        ("c", "result"),
        ("d", "error"),
    ]
    assert responses[0]["error"]["code"] == "unknown_method"
    assert responses[1]["error"]["code"] == "unsupported_version"
    assert responses[3]["error"]["code"] == "invalid_params"
    assert responses[3]["error"]["details"] == {"field": "job_id"}


def test_shutdown_acknowledges_and_stops(mock_env):
    code, responses = run(
        '{"v":1,"id":"s","method":"shutdown"}',
        '{"v":1,"id":"ignored","method":"health"}',
    )
    assert code == 0
    assert responses == [
        {"v": 1, "id": "s", "type": "result", "result": {"status": "shutting_down"}}
    ]


def test_control_methods(mock_env):
    _, responses = run(
        '{"v":1,"id":"hw","method":"hardware.info"}',
        '{"v":1,"id":"m","method":"models.list"}',
        '{"v":1,"id":"a","method":"adapters.list"}',
        '{"v":1,"id":"l","method":"job.list"}',
    )
    by_id = {r["id"]: r for r in responses}
    assert by_id["hw"]["result"]["device"] in {"cpu", "mps", "cuda"}
    assert by_id["hw"]["result"]["available"]["cpu"] is True
    assert all(m["installed"] is False for m in by_id["m"]["result"]["models"])
    assert by_id["a"]["result"]["detector"]["id"] == "mock"
    assert by_id["l"]["result"] == {"jobs": []}


def test_process_stdout_contains_only_protocol_messages(mock_env):
    import os

    proc = subprocess.run(
        [sys.executable, "-m", "reefchronicle_worker"],
        input='{"v":1,"id":"h","method":"health"}\n{"v":1,"id":"s","method":"shutdown"}\n',
        capture_output=True,
        text=True,
        timeout=60,
        check=True,
        env={**os.environ, **mock_env},
    )
    responses = [json.loads(line) for line in proc.stdout.splitlines()]
    assert [r["id"] for r in responses] == ["h", "s"]
    assert "ready" in proc.stderr


def test_cli_lists_models_without_starting_the_protocol(mock_env):
    import os

    proc = subprocess.run(
        [sys.executable, "-m", "reefchronicle_worker", "--list-models"],
        capture_output=True,
        text=True,
        timeout=60,
        check=True,
        env={**os.environ, **mock_env},
    )
    assert "grounding-dino-tiny" in proc.stdout and "not installed" in proc.stdout


def test_native_libraries_never_see_the_protocol_pipe():
    """A library that touches stdin must get the null device, not the pipe being read."""
    code = (
        "import os; from reefchronicle_worker.server import _claim_protocol_stdin as claim;"
        "pipe = claim(); print(os.read(0, 1), ascii(pipe.readline()))"
    )
    done = subprocess.run(
        [sys.executable, "-c", code],
        input="caf\u00e9\n".encode(),
        capture_output=True,
        timeout=60,
        check=True,
    )
    assert done.stdout.decode().split() == ["b''", "'caf\\xe9\\n'"]
