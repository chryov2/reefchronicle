"""Shared helpers for PyTorch-backed adapters (lazy imports, local-only weights)."""

from __future__ import annotations

import logging
from typing import Any

import numpy as np

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters.base import AcceleratorError, AdapterUnavailable

log = logging.getLogger("reefchronicle_worker.adapters")


def require_torch() -> Any:
    torch = hardware.torch_module()
    if torch is None:
        raise AdapterUnavailable(
            "PyTorch is not installed; run `uv sync --extra ml` in services/ai-worker"
        )
    return torch


def require_model(model_id: str) -> models.ModelSpec:
    spec = models.get(model_id)
    if spec is None:
        raise AdapterUnavailable(f"unknown model {model_id!r}", model_id)
    if not spec.installed():
        raise AdapterUnavailable(
            f"model {model_id!r} ({spec.repo_id}) is not installed; "
            f"run models.install or `uv run reefchronicle-worker --install {model_id}`",
            model_id,
        )
    return spec


def readiness(model_id: str) -> tuple[bool, str | None]:
    if not hardware.ml_available():
        return False, "PyTorch not installed (uv sync --extra ml)"
    spec = models.get(model_id)
    if spec is None:
        return False, f"unknown model {model_id}"
    if not spec.installed():
        return False, f"weights for {spec.repo_id} not installed (models.install {model_id})"
    return True, None


def to_pil(image_bgr: np.ndarray) -> Any:
    from PIL import Image

    return Image.fromarray(image_bgr[..., ::-1].copy())


def wrap_accelerator_errors(exc: BaseException) -> BaseException:
    if hardware.is_accelerator_error(exc):
        return AcceleratorError(str(exc))
    return exc


class TorchAdapterBase:
    """Mixin: device management plus CPU retry on accelerator failure."""

    model_id: str = ""
    device: str = "cpu"
    _loaded: bool = False

    def __init__(self, device: str | None = None) -> None:
        self.device = hardware.select_device(device)
        self.notes: list[str] = []

    def ready(self) -> tuple[bool, str | None]:
        return readiness(self.model_id)

    def spec(self) -> models.ModelSpec:
        return require_model(self.model_id)

    def snapshot(self) -> str:
        snap = self.spec().snapshot_path()
        assert snap is not None
        return str(snap)

    def fall_back_to_cpu(self, reason: str) -> None:
        if self.device == "cpu":
            return
        log.warning("%s: falling back to CPU after accelerator error: %s", self.model_id, reason)
        hardware.empty_cache(self.device)
        self.notes.append(f"cpu_fallback: {reason[:200]}")
        self.device = "cpu"
        self.unload()
        self.load()

    def unload(self) -> None:
        self._loaded = False
