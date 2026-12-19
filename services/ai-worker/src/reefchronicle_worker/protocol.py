"""Worker protocol v1: newline-delimited JSON over stdin/stdout.

Specification: docs/ai/worker-protocol.md.

stdout carries protocol messages only; logs go to stderr. Large binary data
(frames, masks, embeddings, clips) is exchanged by local file path and is never
written inline to the protocol stream.
"""

from __future__ import annotations

import json
from dataclasses import dataclass
from typing import Any

PROTOCOL_VERSION = 1

INVALID_REQUEST = "invalid_request"
UNSUPPORTED_VERSION = "unsupported_version"
UNKNOWN_METHOD = "unknown_method"
INTERNAL_ERROR = "internal_error"


class ProtocolError(Exception):
    def __init__(self, code: str, message: str, request_id: str | None = None) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.request_id = request_id


@dataclass(frozen=True)
class Request:
    id: str
    method: str
    params: dict[str, Any]


def parse_request(line: str) -> Request:
    try:
        message = json.loads(line)
    except json.JSONDecodeError as exc:
        raise ProtocolError(INVALID_REQUEST, f"invalid JSON: {exc.msg}") from exc
    if not isinstance(message, dict):
        raise ProtocolError(INVALID_REQUEST, "message must be a JSON object")

    request_id = message.get("id")
    if not isinstance(request_id, str) or not request_id:
        raise ProtocolError(INVALID_REQUEST, "'id' must be a non-empty string")

    if message.get("v") != PROTOCOL_VERSION:
        raise ProtocolError(
            UNSUPPORTED_VERSION,
            f"protocol version {message.get('v')!r} is not supported; expected {PROTOCOL_VERSION}",
            request_id,
        )

    method = message.get("method")
    if not isinstance(method, str) or not method:
        raise ProtocolError(INVALID_REQUEST, "'method' must be a non-empty string", request_id)

    params = message.get("params", {})
    if not isinstance(params, dict):
        raise ProtocolError(INVALID_REQUEST, "'params' must be a JSON object", request_id)

    return Request(id=request_id, method=method, params=params)


def encode(message: dict[str, Any]) -> str:
    """Serialize one message as a single line (JSON never contains raw newlines)."""
    return json.dumps(message, separators=(",", ":"), ensure_ascii=False) + "\n"


def result_message(request_id: str, result: dict[str, Any]) -> str:
    return encode({"v": PROTOCOL_VERSION, "id": request_id, "type": "result", "result": result})


def error_message(request_id: str | None, code: str, message: str) -> str:
    return encode(
        {
            "v": PROTOCOL_VERSION,
            "id": request_id,
            "type": "error",
            "error": {"code": code, "message": message},
        }
    )
