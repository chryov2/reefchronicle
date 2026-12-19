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
INVALID_PARAMS = "invalid_params"
UNSUPPORTED_VERSION = "unsupported_version"
UNKNOWN_METHOD = "unknown_method"
UNKNOWN_JOB = "unknown_job"
JOB_BUSY = "job_busy"
MODEL_UNAVAILABLE = "model_unavailable"
HARDWARE_ERROR = "hardware_error"
INTERNAL_ERROR = "internal_error"


class ProtocolError(Exception):
    """An error that is reported to the host as a structured protocol error."""

    def __init__(
        self,
        code: str,
        message: str,
        request_id: str | None = None,
        details: dict[str, Any] | None = None,
    ) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.request_id = request_id
        self.details = details or {}


class InvalidParams(ProtocolError):
    def __init__(self, message: str, field: str | None = None) -> None:
        details = {"field": field} if field else {}
        super().__init__(INVALID_PARAMS, message, details=details)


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
    return json.dumps(message, separators=(",", ":"), ensure_ascii=False, default=_default) + "\n"


def _default(value: Any) -> Any:
    # numpy scalars / arrays and paths may leak into results; make them JSON-safe.
    if hasattr(value, "tolist"):
        return value.tolist()
    if hasattr(value, "__fspath__"):
        return str(value)
    raise TypeError(f"Object of type {type(value).__name__} is not JSON serializable")


def result_message(request_id: str, result: dict[str, Any]) -> str:
    return encode({"v": PROTOCOL_VERSION, "id": request_id, "type": "result", "result": result})


def error_message(
    request_id: str | None,
    code: str,
    message: str,
    details: dict[str, Any] | None = None,
) -> str:
    error: dict[str, Any] = {"code": code, "message": message}
    if details:
        error["details"] = details
    return encode({"v": PROTOCOL_VERSION, "id": request_id, "type": "error", "error": error})


def event_message(event: str, job_id: str | None, data: dict[str, Any]) -> str:
    return encode(
        {"v": PROTOCOL_VERSION, "type": "event", "event": event, "job_id": job_id, "data": data}
    )


# ── Param helpers ────────────────────────────────────────────────────────────


def require(params: dict[str, Any], key: str, kind: type | tuple[type, ...]) -> Any:
    value = params.get(key)
    if value is None:
        raise InvalidParams(f"'{key}' is required", key)
    if not isinstance(value, kind) or (kind is int and isinstance(value, bool)):
        raise InvalidParams(f"'{key}' has the wrong type", key)
    return value


def optional(
    params: dict[str, Any], key: str, kind: type | tuple[type, ...], default: Any = None
) -> Any:
    value = params.get(key)
    if value is None:
        return default
    if not isinstance(value, kind):
        raise InvalidParams(f"'{key}' has the wrong type", key)
    return value
