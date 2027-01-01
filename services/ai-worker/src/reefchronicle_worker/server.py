"""Worker main loop.

The protocol thread reads one request per stdin line and answers every request with exactly
one terminal response. Long-running work runs in the :class:`JobManager` and reports back
through ``event`` messages. All stdout writes go through one lock so lines never interleave.
"""

from __future__ import annotations

import argparse
import logging
import os
import platform
import sys
import threading
from collections.abc import Callable
from typing import Any, TextIO

from reefchronicle_worker import __version__, hardware, models
from reefchronicle_worker.adapters.registry import AdapterRegistry
from reefchronicle_worker.jobs import JOB_KINDS
from reefchronicle_worker.jobs.manager import JobManager
from reefchronicle_worker.protocol import (
    INTERNAL_ERROR,
    PROTOCOL_VERSION,
    UNKNOWN_METHOD,
    ProtocolError,
    error_message,
    event_message,
    parse_request,
    require,
    result_message,
)

log = logging.getLogger("reefchronicle_worker")

Handler = Callable[[dict[str, Any]], dict[str, Any]]

CAPABILITIES = ["jobs", "events", "hardware", "models", "adapters", "resume", "cancel"]


class Writer:
    """Serializes protocol writes from the control thread and the job thread."""

    def __init__(self, stream: TextIO) -> None:
        self.stream = stream
        self.lock = threading.Lock()

    def write(self, line: str) -> None:
        with self.lock:
            self.stream.write(line)
            self.stream.flush()


class Worker:
    def __init__(self, writer: Writer) -> None:
        self.writer = writer
        self.registry = AdapterRegistry()
        self.jobs = JobManager(self.emit, self.registry, JOB_KINDS)
        self.handlers: dict[str, Handler] = {
            "health": self.health,
            "hardware.info": lambda _p: hardware.info(),
            "models.list": lambda _p: {
                "models": models.catalogue(),
                "models_dir": str(models.models_dir()),
            },
            "models.install": self.models_install,
            "adapters.list": lambda _p: self.registry.describe(),
            "job.start": self.jobs.start,
            "job.status": lambda p: self.jobs.status(require(p, "job_id", str)),
            "job.cancel": lambda p: self.jobs.cancel(require(p, "job_id", str)),
            "job.list": lambda _p: self.jobs.list(),
        }

    def emit(self, event: str, job_id: str | None, data: dict[str, Any]) -> None:
        self.writer.write(event_message(event, job_id, data))

    def health(self, _params: dict[str, Any]) -> dict[str, Any]:
        return {
            "status": "ok",
            "worker_version": __version__,
            "protocol_version": PROTOCOL_VERSION,
            "python_version": platform.python_version(),
            "mock": self.registry.mock_only(),
            "ml_installed": hardware.ml_available(),
            "capabilities": CAPABILITIES,
            "device": hardware.select_device(),
            "models_dir": str(models.models_dir()),
            "job_kinds": sorted(JOB_KINDS),
        }

    def models_install(self, params: dict[str, Any]) -> dict[str, Any]:
        model_id = require(params, "model_id", str)
        from reefchronicle_worker.ids import uuid7

        job_id = params.get("job_id") or uuid7()
        workspace = params.get("workspace_dir")
        if not workspace:
            workspace = str(models.models_dir() / "install-jobs" / job_id)
            os.makedirs(workspace, exist_ok=True)
        return self.jobs.start(
            {
                "kind": "model_install",
                "job_id": job_id,
                "workspace_dir": workspace,
                "params": {"model_id": model_id},
            }
        )

    def serve(self, stdin: TextIO) -> int:
        """Process requests until `shutdown` or EOF. Returns the process exit code."""
        try:
            for line in stdin:
                if not line.strip():
                    continue
                if self.handle_line(line):
                    return 0
        finally:
            self.jobs.shutdown()
            self.registry.unload_all()
        return 0

    def handle_line(self, line: str) -> bool:
        """Handle one request line. Returns True when the worker should stop."""
        try:
            request = parse_request(line)
        except ProtocolError as exc:
            self.writer.write(error_message(exc.request_id, exc.code, exc.message, exc.details))
            return False

        if request.method == "shutdown":
            self.writer.write(result_message(request.id, {"status": "shutting_down"}))
            return True

        handler = self.handlers.get(request.method)
        if handler is None:
            self.writer.write(
                error_message(request.id, UNKNOWN_METHOD, f"unknown method '{request.method}'")
            )
            return False

        try:
            result = handler(request.params)
        except ProtocolError as exc:
            self.writer.write(error_message(request.id, exc.code, exc.message, exc.details))
        except Exception:
            log.exception("method %s failed", request.method)
            self.writer.write(error_message(request.id, INTERNAL_ERROR, "internal worker error"))
        else:
            self.writer.write(result_message(request.id, result))
        return False


def serve(stdin: TextIO, stdout: TextIO) -> int:
    """Compatibility entry point used by tests: run a worker over the given streams."""
    return Worker(Writer(stdout)).serve(stdin)


def _claim_protocol_stdout() -> TextIO:
    """Reserve the real stdout for protocol messages.

    File descriptor 1 is redirected to stderr so that stray output from Python code
    or native libraries (model runtimes, OpenCV) can never corrupt the protocol stream.
    """
    protocol_fd = os.dup(sys.stdout.fileno())
    os.dup2(sys.stderr.fileno(), sys.stdout.fileno())
    sys.stdout = sys.stderr
    return os.fdopen(protocol_fd, "w", encoding="utf-8", buffering=1)


def _claim_protocol_stdin() -> TextIO:
    """Reserve the real stdin for protocol messages.

    File descriptor 0 is redirected to the null device. On Windows, loading some native
    libraries (SciPy's BLAS) queries the process's stdin and blocks for as long as another
    thread waits to read from that pipe, so a job would hang on its first model import.
    """
    protocol_fd = os.dup(sys.stdin.fileno())
    null_fd = os.open(os.devnull, os.O_RDONLY)
    os.dup2(null_fd, sys.stdin.fileno())
    os.close(null_fd)
    return os.fdopen(protocol_fd, "r", encoding="utf-8")


def _cli_install(model_ids: list[str]) -> int:
    """`reefchronicle-worker --install <model-id>...`: explicit, bounded downloads."""
    code = 0
    for model_id in model_ids:
        spec = models.get(model_id)
        if spec is None:
            print(f"unknown model {model_id!r}; known: {sorted(models.BY_ID)}", file=sys.stderr)
            code = 2
            continue
        if spec.installed():
            print(f"{model_id}: already installed at {spec.snapshot_path()}", file=sys.stderr)
            continue
        print(
            f"{model_id}: downloading {spec.repo_id} "
            f"(~{spec.size_bytes // (1024 * 1024)} MB, {spec.license})",
            file=sys.stderr,
        )
        last = -1

        def show(p: float, m: str) -> None:
            nonlocal last
            pct = int(p * 100)
            if pct // 10 != last // 10:
                last = pct
                print(f"  {pct:3d}% {m}", file=sys.stderr)

        try:
            path = models.install(spec, progress=show)
        except Exception as exc:
            print(f"{model_id}: failed: {exc}", file=sys.stderr)
            code = 1
        else:
            print(f"{model_id}: installed at {path}", file=sys.stderr)
    return code


def main(argv: list[str] | None = None) -> None:
    parser = argparse.ArgumentParser(
        prog="reefchronicle-worker", description="ReefChronicle local AI worker"
    )
    parser.add_argument(
        "--install", nargs="+", metavar="MODEL_ID", help="install model weights and exit"
    )
    parser.add_argument(
        "--list-models", action="store_true", help="print the model catalogue and exit"
    )
    args = parser.parse_args(argv)

    logging.basicConfig(
        stream=sys.stderr,
        level=os.environ.get("REEFCHRONICLE_WORKER_LOG_LEVEL", "INFO").upper(),
        format="%(asctime)s %(levelname)s %(name)s: %(message)s",
    )
    models.configure_environment()

    if args.list_models:
        for m in models.catalogue():
            flag = "installed" if m["installed"] else "not installed"
            print(f"{m['id']:<22} {m['role']:<20} {m['license']:<11} {flag}  {m['source_url']}")
        raise SystemExit(0)
    if args.install:
        raise SystemExit(_cli_install(args.install))

    protocol_in = _claim_protocol_stdin()
    protocol_out = _claim_protocol_stdout()
    log.info(
        "worker %s ready (protocol v%d, device %s, models %s)",
        __version__,
        PROTOCOL_VERSION,
        hardware.select_device(),
        models.models_dir(),
    )
    raise SystemExit(serve(protocol_in, protocol_out))
