import io
import json
import subprocess
import sys

from reefchronicle_worker.server import serve


def run(*lines: str) -> tuple[int, list[dict]]:
    stdout = io.StringIO()
    code = serve(io.StringIO("".join(f"{line}\n" for line in lines)), stdout)
    return code, [json.loads(line) for line in stdout.getvalue().splitlines()]


def test_health_reports_mock_worker():
    code, [response] = run('{"v":1,"id":"h","method":"health"}')
    assert code == 0
    assert response["id"] == "h"
    assert response["type"] == "result"
    result = response["result"]
    assert result["status"] == "ok"
    assert result["protocol_version"] == 1
    assert result["mock"] is True


def test_unknown_method_and_bad_version_return_errors_and_keep_serving():
    _, responses = run(
        '{"v":1,"id":"a","method":"detect"}',
        '{"v":9,"id":"b","method":"health"}',
        "",
        '{"v":1,"id":"c","method":"health"}',
    )
    assert [(r["id"], r["type"]) for r in responses] == [
        ("a", "error"),
        ("b", "error"),
        ("c", "result"),
    ]
    assert responses[0]["error"]["code"] == "unknown_method"
    assert responses[1]["error"]["code"] == "unsupported_version"


def test_shutdown_acknowledges_and_stops():
    code, responses = run(
        '{"v":1,"id":"s","method":"shutdown"}',
        '{"v":1,"id":"ignored","method":"health"}',
    )
    assert code == 0
    assert responses == [
        {"v": 1, "id": "s", "type": "result", "result": {"status": "shutting_down"}}
    ]


def test_process_stdout_contains_only_protocol_messages():
    proc = subprocess.run(
        [sys.executable, "-m", "reefchronicle_worker"],
        input='{"v":1,"id":"h","method":"health"}\n{"v":1,"id":"s","method":"shutdown"}\n',
        capture_output=True,
        text=True,
        timeout=30,
        check=True,
    )
    responses = [json.loads(line) for line in proc.stdout.splitlines()]
    assert [r["id"] for r in responses] == ["h", "s"]
    assert "ready" in proc.stderr
