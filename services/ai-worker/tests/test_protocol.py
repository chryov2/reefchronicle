import json

import pytest

from reefchronicle_worker.protocol import (
    INVALID_REQUEST,
    UNSUPPORTED_VERSION,
    ProtocolError,
    encode,
    error_message,
    parse_request,
    result_message,
)


def test_parses_valid_request_with_default_params():
    request = parse_request('{"v":1,"id":"r1","method":"health"}')
    assert (request.id, request.method, request.params) == ("r1", "health", {})


@pytest.mark.parametrize(
    ("line", "code", "request_id"),
    [
        ("not json", INVALID_REQUEST, None),
        ("[1,2]", INVALID_REQUEST, None),
        ('{"v":1,"method":"health"}', INVALID_REQUEST, None),
        ('{"v":2,"id":"r2","method":"health"}', UNSUPPORTED_VERSION, "r2"),
        ('{"id":"r3","method":"health"}', UNSUPPORTED_VERSION, "r3"),
        ('{"v":1,"id":"r4"}', INVALID_REQUEST, "r4"),
        ('{"v":1,"id":"r5","method":"health","params":[]}', INVALID_REQUEST, "r5"),
    ],
)
def test_rejects_malformed_requests(line, code, request_id):
    with pytest.raises(ProtocolError) as exc_info:
        parse_request(line)
    assert exc_info.value.code == code
    assert exc_info.value.request_id == request_id


def test_messages_are_single_lines():
    line = encode({"text": "multi\nline", "species": "Chelonia mydas"})
    assert line.endswith("\n")
    assert line.count("\n") == 1


def test_result_and_error_envelopes():
    assert json.loads(result_message("a", {"x": 1})) == {
        "v": 1,
        "id": "a",
        "type": "result",
        "result": {"x": 1},
    }
    assert json.loads(error_message(None, "invalid_request", "bad")) == {
        "v": 1,
        "id": None,
        "type": "error",
        "error": {"code": "invalid_request", "message": "bad"},
    }
