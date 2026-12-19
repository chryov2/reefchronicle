"""Job manager: a queue, one runner thread, cooperative cancellation and checkpoints.

Control methods run on the protocol thread; jobs run here. Jobs communicate with the host
only through events (``emit``) and files in their workspace directory.
"""

from __future__ import annotations

import contextlib
import json
import logging
import os
import queue
import threading
import time
import traceback
from collections.abc import Callable
from dataclasses import dataclass, field
from datetime import UTC, datetime
from pathlib import Path
from typing import Any

from reefchronicle_worker import hardware
from reefchronicle_worker.adapters.base import AcceleratorError, AdapterUnavailable
from reefchronicle_worker.adapters.registry import AdapterRegistry
from reefchronicle_worker.protocol import (
    HARDWARE_ERROR,
    INTERNAL_ERROR,
    INVALID_PARAMS,
    JOB_BUSY,
    MODEL_UNAVAILABLE,
    UNKNOWN_JOB,
    InvalidParams,
    ProtocolError,
)

log = logging.getLogger("reefchronicle_worker.jobs")

Emit = Callable[[str, str | None, dict[str, Any]], None]
JobFn = Callable[["JobContext", dict[str, Any]], dict[str, Any]]

MAX_QUEUE = 16
PROGRESS_INTERVAL_S = 0.2
CHECKPOINT_FILE = "checkpoint.json"


class CancelledError(Exception):
    """Raised inside a job when cancellation was requested."""


def now_iso() -> str:
    return datetime.now(UTC).isoformat(timespec="milliseconds").replace("+00:00", "Z")


@dataclass
class JobRecord:
    job_id: str
    kind: str
    workspace_dir: str
    params: dict[str, Any]
    resume: bool = False
    status: str = "queued"  # queued | running | cancelling | finished | failed | cancelled
    stage: str | None = None
    progress: float = 0.0
    message: str | None = None
    created_at: str = field(default_factory=now_iso)
    started_at: str | None = None
    finished_at: str | None = None
    error: dict[str, Any] | None = None
    result: dict[str, Any] | None = None
    cancel_event: threading.Event = field(default_factory=threading.Event, repr=False)

    def to_dict(self) -> dict[str, Any]:
        return {
            "job_id": self.job_id,
            "kind": self.kind,
            "status": self.status,
            "stage": self.stage,
            "progress": round(self.progress, 4),
            "message": self.message,
            "created_at": self.created_at,
            "started_at": self.started_at,
            "finished_at": self.finished_at,
            "error": self.error,
            "result": self.result,
            "workspace_dir": self.workspace_dir,
            "resume": self.resume,
        }


class JobContext:
    """What a job function receives: progress, checkpoints, cancellation, adapters."""

    def __init__(self, record: JobRecord, emit: Emit, registry: AdapterRegistry) -> None:
        self.record = record
        self.emit = emit
        self.registry = registry
        self.workspace = Path(record.workspace_dir)
        self.job_id = record.job_id
        self.params = record.params
        self._last_progress_emit = 0.0
        self.started = time.monotonic()
        self.notes: list[str] = []
        self._resume_state: tuple[str, dict[str, Any]] | None = None

    # ── cancellation ──
    def should_cancel(self) -> bool:
        return self.record.cancel_event.is_set()

    def set_resume_state(self, stage: str, data: dict[str, Any]) -> None:
        """Register the live state dict so a cancellation can checkpoint it immediately."""
        self._resume_state = (stage, data)

    def check_cancelled(self) -> None:
        if self.should_cancel():
            if self._resume_state is not None:
                stage, data = self._resume_state
                try:
                    self.checkpoint(stage, data)
                except OSError:
                    log.exception("could not write cancellation checkpoint")
            raise CancelledError()

    # ── progress ──
    def stage(self, name: str, message: str | None = None) -> None:
        self.record.stage = name
        self.record.progress = 0.0
        self.record.message = message
        self._last_progress_emit = 0.0
        self.progress(0.0, message or name, force=True)

    def progress(
        self,
        fraction: float,
        message: str | None = None,
        *,
        items_done: int | None = None,
        items_total: int | None = None,
        force: bool = False,
    ) -> None:
        self.record.progress = max(0.0, min(1.0, float(fraction)))
        if message is not None:
            self.record.message = message
        now = time.monotonic()
        if not force and now - self._last_progress_emit < PROGRESS_INTERVAL_S:
            return
        self._last_progress_emit = now
        data: dict[str, Any] = {
            "stage": self.record.stage,
            "progress": round(self.record.progress, 4),
            "message": self.record.message,
            "elapsed_s": round(now - self.started, 2),
        }
        if items_total:
            data["items_done"] = items_done
            data["items_total"] = items_total
            if items_done and now > self.started:
                rate = items_done / (now - self.started)
                data["eta_s"] = round((items_total - items_done) / rate, 1) if rate > 0 else None
        self.emit("job.progress", self.job_id, data)

    def partial(
        self, stage: str, artifact: str, path: str | os.PathLike[str], **extra: Any
    ) -> None:
        self.emit(
            "job.partial",
            self.job_id,
            {"stage": stage, "artifact": artifact, "path": str(path), **extra},
        )

    # ── checkpoints ──
    @property
    def checkpoint_path(self) -> Path:
        return self.workspace / CHECKPOINT_FILE

    def checkpoint(self, stage: str, data: dict[str, Any]) -> None:
        payload = {
            "job_id": self.job_id,
            "kind": self.record.kind,
            "stage": stage,
            "saved_at": now_iso(),
            "data": data,
        }
        write_json_atomic(self.checkpoint_path, payload)
        self.emit(
            "job.checkpoint",
            self.job_id,
            {"stage": stage, "checkpoint_path": str(self.checkpoint_path)},
        )

    def load_checkpoint(self) -> dict[str, Any] | None:
        if not self.record.resume or not self.checkpoint_path.exists():
            return None
        try:
            payload = json.loads(self.checkpoint_path.read_text("utf-8"))
        except (OSError, json.JSONDecodeError):
            return None
        if payload.get("kind") != self.record.kind:
            return None
        return payload

    def clear_checkpoint(self) -> None:
        with contextlib.suppress(OSError):
            self.checkpoint_path.unlink(missing_ok=True)

    # ── files ──
    def path(self, *parts: str) -> Path:
        p = self.workspace.joinpath(*parts)
        p.parent.mkdir(parents=True, exist_ok=True)
        return p

    def write_json(self, relative: str, data: dict[str, Any] | list[Any]) -> Path:
        p = self.path(relative)
        write_json_atomic(p, data)
        return p


def write_json_atomic(path: Path, data: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    tmp = path.with_suffix(path.suffix + ".tmp")
    tmp.write_text(
        json.dumps(data, separators=(",", ":"), ensure_ascii=False, default=_json_default), "utf-8"
    )
    os.replace(tmp, path)


def _json_default(value: Any) -> Any:
    if hasattr(value, "tolist"):
        return value.tolist()
    if hasattr(value, "__fspath__"):
        return str(value)
    raise TypeError(f"Object of type {type(value).__name__} is not JSON serializable")


class JobManager:
    def __init__(self, emit: Emit, registry: AdapterRegistry, kinds: dict[str, JobFn]) -> None:
        self.emit = emit
        self.registry = registry
        self.kinds = kinds
        self.jobs: dict[str, JobRecord] = {}
        self._queue: queue.Queue[JobRecord | None] = queue.Queue()
        self._lock = threading.Lock()
        self._current: JobRecord | None = None
        self._stopping = False
        self._thread = threading.Thread(target=self._run_loop, name="job-runner", daemon=True)
        self._thread.start()

    # ── control API ──
    def start(self, params: dict[str, Any]) -> dict[str, Any]:
        kind = params.get("kind")
        if not isinstance(kind, str) or kind not in self.kinds:
            raise InvalidParams(
                f"unknown job kind {kind!r}; expected one of {sorted(self.kinds)}", "kind"
            )
        job_id = params.get("job_id")
        if not isinstance(job_id, str) or not job_id:
            raise InvalidParams("'job_id' must be a non-empty string", "job_id")
        workspace = params.get("workspace_dir")
        if not isinstance(workspace, str) or not workspace:
            raise InvalidParams("'workspace_dir' must be a non-empty string", "workspace_dir")
        if not Path(workspace).is_dir():
            raise InvalidParams(f"workspace_dir does not exist: {workspace}", "workspace_dir")
        job_params = params.get("params", {})
        if not isinstance(job_params, dict):
            raise InvalidParams("'params' must be an object", "params")
        resume = bool(params.get("resume", False))
        with self._lock:
            existing = self.jobs.get(job_id)
            if existing is not None and existing.status in {"queued", "running", "cancelling"}:
                raise ProtocolError(JOB_BUSY, f"job {job_id} is already {existing.status}")
            if self._queue.qsize() >= MAX_QUEUE:
                raise ProtocolError(JOB_BUSY, "job queue is full")
            record = JobRecord(
                job_id=job_id, kind=kind, workspace_dir=workspace, params=job_params, resume=resume
            )
            self.jobs[job_id] = record
        self._queue.put(record)
        return {"job_id": job_id, "status": "queued", "queue_position": self._queue.qsize()}

    def status(self, job_id: str) -> dict[str, Any]:
        record = self.jobs.get(job_id)
        if record is None:
            raise ProtocolError(UNKNOWN_JOB, f"unknown job {job_id!r}")
        return record.to_dict()

    def cancel(self, job_id: str) -> dict[str, Any]:
        record = self.jobs.get(job_id)
        if record is None:
            raise ProtocolError(UNKNOWN_JOB, f"unknown job {job_id!r}")
        with self._lock:
            if record.status == "queued":
                record.status = "cancelled"
                record.finished_at = now_iso()
                record.cancel_event.set()
                self.emit("job.cancelled", job_id, {"stage": None, "checkpoint_path": None})
                return {"job_id": job_id, "status": "cancelled"}
            if record.status == "running":
                record.status = "cancelling"
                record.cancel_event.set()
                return {"job_id": job_id, "status": "cancelling"}
        return {"job_id": job_id, "status": record.status}

    def list(self) -> dict[str, Any]:
        return {"jobs": [r.to_dict() for r in self.jobs.values()]}

    def shutdown(self, timeout_s: float = 10.0) -> None:
        self._stopping = True
        with self._lock:
            current = self._current
            if current is not None:
                current.cancel_event.set()
                current.status = "cancelling"
            while not self._queue.empty():
                try:
                    queued = self._queue.get_nowait()
                except queue.Empty:
                    break
                if queued is not None:
                    queued.status = "cancelled"
                    queued.finished_at = now_iso()
        self._queue.put(None)
        self._thread.join(timeout_s)

    # ── runner ──
    def _run_loop(self) -> None:
        while True:
            record = self._queue.get()
            if record is None:
                return
            if record.status != "queued":
                continue
            self._run(record)

    def _run(self, record: JobRecord) -> None:
        fn = self.kinds[record.kind]
        with self._lock:
            self._current = record
            record.status = "running"
            record.started_at = now_iso()
        ctx = JobContext(record, self.emit, self.registry)
        self.emit(
            "job.started",
            record.job_id,
            {"kind": record.kind, "stage": None, "resume": record.resume},
        )
        try:
            result = fn(ctx, record.params)
            if ctx.notes:
                result.setdefault("notes", []).extend(ctx.notes)
            record.result = result
            record.status = "finished"
            record.progress = 1.0
            record.finished_at = now_iso()
            ctx.clear_checkpoint()
            self.emit(
                "job.finished",
                record.job_id,
                {"result": result, "duration_s": round(time.monotonic() - ctx.started, 3)},
            )
        except CancelledError:
            record.status = "cancelled"
            record.finished_at = now_iso()
            self.emit(
                "job.cancelled",
                record.job_id,
                {
                    "stage": record.stage,
                    "checkpoint_path": str(ctx.checkpoint_path)
                    if ctx.checkpoint_path.exists()
                    else None,
                },
            )
        except Exception as exc:
            error = classify_error(exc)
            log.error("job %s (%s) failed: %s", record.job_id, record.kind, error["message"])
            log.debug("%s", traceback.format_exc())
            record.status = "failed"
            record.error = error
            record.finished_at = now_iso()
            self.emit("job.failed", record.job_id, {"error": error, "stage": record.stage})
        finally:
            with self._lock:
                self._current = None
            hardware.empty_cache(hardware.select_device())


def classify_error(exc: BaseException) -> dict[str, Any]:
    if isinstance(exc, AdapterUnavailable):
        return {
            "code": MODEL_UNAVAILABLE,
            "message": str(exc),
            "details": {"model_id": exc.model_id},
            "retryable": False,
        }
    if isinstance(exc, AcceleratorError) or hardware.is_accelerator_error(exc):
        return {
            "code": HARDWARE_ERROR,
            "message": str(exc)[:500],
            "details": {"type": type(exc).__name__},
            "retryable": True,
        }
    if isinstance(exc, InvalidParams):
        return {
            "code": INVALID_PARAMS,
            "message": exc.message,
            "details": exc.details,
            "retryable": False,
        }
    if isinstance(exc, ProtocolError):
        return {
            "code": exc.code,
            "message": exc.message,
            "details": exc.details,
            "retryable": False,
        }
    if isinstance(exc, (FileNotFoundError, PermissionError)):
        return {"code": INVALID_PARAMS, "message": str(exc), "details": {}, "retryable": False}
    retryable = isinstance(exc, (OSError, TimeoutError, InterruptedError))
    return {
        "code": INTERNAL_ERROR,
        "message": f"{type(exc).__name__}: {exc}"[:500],
        "details": {"type": type(exc).__name__},
        "retryable": retryable,
    }
