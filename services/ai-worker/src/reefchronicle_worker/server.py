"""Worker main loop: one request per stdin line, exactly one response per request on stdout."""

from __future__ import annotations

import logging
import os
import platform
import sys
from collections.abc import Callable
from typing import Any, TextIO

from reefchronicle_worker import __version__
from reefchronicle_worker.protocol import (
    INTERNAL_ERROR,
    PROTOCOL_VERSION,
    UNKNOWN_METHOD,
    ProtocolError,
    error_message,
    parse_request,
    result_message,
)

log = logging.getLogger("reefchronicle_worker")

Handler = Callable[[dict[str, Any]], dict[str, Any]]


def handle_health(_params: dict[str, Any]) -> dict[str, Any]:
    return {
        "status": "ok",
        "worker_version": __version__,
        "protocol_version": PROTOCOL_VERSION,
        "python_version": platform.python_version(),
        # Phase 0 ships no detector/segmenter/tracker/classifier adapters.
        "mock": True,
    }


HANDLERS: dict[str, Handler] = {"health": handle_health}


def serve(stdin: TextIO, stdout: TextIO) -> int:
    """Process requests until `shutdown` or EOF. Returns the process exit code."""
    for line in stdin:
        if not line.strip():
            continue
        try:
            request = parse_request(line)
        except ProtocolError as exc:
            _write(stdout, error_message(exc.request_id, exc.code, exc.message))
            continue

        if request.method == "shutdown":
            _write(stdout, result_message(request.id, {"status": "shutting_down"}))
            return 0

        handler = HANDLERS.get(request.method)
        if handler is None:
            _write(
                stdout,
                error_message(request.id, UNKNOWN_METHOD, f"unknown method '{request.method}'"),
            )
            continue

        try:
            result = handler(request.params)
        except Exception:
            log.exception("method %s failed", request.method)
            _write(stdout, error_message(request.id, INTERNAL_ERROR, "internal worker error"))
        else:
            _write(stdout, result_message(request.id, result))
    return 0


def _write(stdout: TextIO, line: str) -> None:
    stdout.write(line)
    stdout.flush()


def _claim_protocol_stdout() -> TextIO:
    """Reserve the real stdout for protocol messages.

    File descriptor 1 is redirected to stderr so that stray output from Python code
    or native libraries (e.g. future model runtimes) can never corrupt the protocol stream.
    """
    protocol_fd = os.dup(sys.stdout.fileno())
    os.dup2(sys.stderr.fileno(), sys.stdout.fileno())
    sys.stdout = sys.stderr
    return os.fdopen(protocol_fd, "w", encoding="utf-8", buffering=1)


def main() -> None:
    logging.basicConfig(
        stream=sys.stderr,
        level=os.environ.get("REEFCHRONICLE_WORKER_LOG_LEVEL", "INFO").upper(),
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
    )
    sys.stdin.reconfigure(encoding="utf-8")
    protocol_out = _claim_protocol_stdout()
    log.info("worker %s ready (protocol v%d)", __version__, PROTOCOL_VERSION)
    raise SystemExit(serve(sys.stdin, protocol_out))
