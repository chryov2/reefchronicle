from __future__ import annotations

import contextlib
import json
import os
import subprocess
import sys
import threading
import time
from pathlib import Path

import pytest

from tests.synthetic import make_synthetic_video

REPO_WORKER = Path(__file__).resolve().parents[1]


@pytest.fixture(scope="session")
def synthetic_video(tmp_path_factory: pytest.TempPathFactory) -> str:
    path = tmp_path_factory.mktemp("video") / "synthetic.mp4"
    return make_synthetic_video(path, duration_s=6.0, fps=24.0)


@pytest.fixture(scope="session")
def short_video(tmp_path_factory: pytest.TempPathFactory) -> str:
    path = tmp_path_factory.mktemp("video") / "short.mp4"
    return make_synthetic_video(path, duration_s=2.0, fps=12.0, size=(320, 180))


@pytest.fixture
def mock_env(monkeypatch: pytest.MonkeyPatch, tmp_path: Path) -> dict[str, str]:
    """Force mock adapters and an empty models dir so tests never touch real weights."""
    env = {
        "REEFCHRONICLE_MODELS_DIR": str(tmp_path / "models"),
        "REEFCHRONICLE_ADAPTER_DETECTOR": "mock",
        "REEFCHRONICLE_ADAPTER_SEGMENTER": "mock",
        "REEFCHRONICLE_ADAPTER_TRACKER": "mock",
        "REEFCHRONICLE_ADAPTER_TAXONOMY_CLASSIFIER": "mock",
        "REEFCHRONICLE_ADAPTER_EMBEDDING_EXTRACTOR": "mock",
        "REEFCHRONICLE_DEVICE": "cpu",
    }
    for k, v in env.items():
        monkeypatch.setenv(k, v)
    return env


class WorkerProcess:
    """Drives a real worker subprocess over its stdin/stdout for integration tests."""

    def __init__(self, env: dict[str, str]) -> None:
        self.proc = subprocess.Popen(
            [sys.executable, "-m", "reefchronicle_worker"],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
            encoding="utf-8",
            env={**os.environ, **env},
        )
        self.messages: list[dict] = []
        self._lock = threading.Condition()
        self._reader = threading.Thread(target=self._read, daemon=True)
        self._reader.start()
        self._n = 0

    def _read(self) -> None:
        assert self.proc.stdout is not None
        for line in self.proc.stdout:
            msg = json.loads(line)
            with self._lock:
                self.messages.append(msg)
                self._lock.notify_all()

    def send(self, method: str, params: dict | None = None, request_id: str | None = None) -> str:
        self._n += 1
        request_id = request_id or f"r{self._n}"
        line = json.dumps({"v": 1, "id": request_id, "method": method, "params": params or {}})
        assert self.proc.stdin is not None
        self.proc.stdin.write(line + "\n")
        self.proc.stdin.flush()
        return request_id

    def call(self, method: str, params: dict | None = None, timeout: float = 30.0) -> dict:
        request_id = self.send(method, params)
        return self.wait(
            lambda m: m.get("id") == request_id and m["type"] in {"result", "error"}, timeout
        )

    def wait(self, predicate, timeout: float = 30.0, since: int = 0) -> dict:
        """First message at index >= ``since`` matching ``predicate``."""
        deadline = time.monotonic() + timeout
        with self._lock:
            while True:
                for m in self.messages[since:]:
                    if predicate(m):
                        return m
                remaining = deadline - time.monotonic()
                if remaining <= 0 or (self.proc.poll() is not None and not self._reader.is_alive()):
                    raise TimeoutError(f"no matching message; last: {self.messages[-3:]}")
                self._lock.wait(min(remaining, 0.5))

    def events(self, job_id: str, name: str | None = None) -> list[dict]:
        with self._lock:
            return [
                m
                for m in self.messages
                if m["type"] == "event"
                and m.get("job_id") == job_id
                and (name is None or m["event"] == name)
            ]

    def wait_terminal(self, job_id: str, timeout: float = 120.0, since: int = 0) -> dict:
        return self.wait(
            lambda m: (
                m["type"] == "event"
                and m.get("job_id") == job_id
                and m["event"] in {"job.finished", "job.failed", "job.cancelled"}
            ),
            timeout,
            since,
        )

    def cursor(self) -> int:
        with self._lock:
            return len(self.messages)

    def close(self) -> tuple[int, str]:
        if self.proc.poll() is None:
            with contextlib.suppress(Exception):
                self.call("shutdown", timeout=10)
            try:
                self.proc.wait(timeout=15)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        assert self.proc.stderr is not None
        return self.proc.returncode or 0, self.proc.stderr.read()


@pytest.fixture
def worker(mock_env: dict[str, str]):
    w = WorkerProcess(mock_env)
    yield w
    w.close()
