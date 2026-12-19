"""Hardware detection and device selection (CUDA > MPS > CPU)."""

from __future__ import annotations

import contextlib
import os
import platform
from functools import lru_cache
from typing import Any

# Allow MPS to fall back to CPU for unsupported ops instead of failing the whole job.
os.environ.setdefault("PYTORCH_ENABLE_MPS_FALLBACK", "1")

DEVICE_ENV = "REEFCHRONICLE_DEVICE"


def _memory_total_bytes() -> int | None:
    try:
        return int(os.sysconf("SC_PAGE_SIZE") * os.sysconf("SC_PHYS_PAGES"))
    except (ValueError, OSError, AttributeError):
        return None


@lru_cache(maxsize=1)
def torch_module() -> Any | None:
    try:
        import torch

        return torch
    except Exception:
        return None


def ml_available() -> bool:
    return torch_module() is not None


def info() -> dict[str, Any]:
    torch = torch_module()
    available = {"cuda": False, "mps": False, "cpu": True}
    torch_version = None
    device_name = platform.processor() or platform.machine() or "cpu"
    if torch is not None:
        torch_version = str(torch.__version__)
        try:
            available["cuda"] = bool(torch.cuda.is_available())
        except Exception:
            available["cuda"] = False
        try:
            available["mps"] = bool(torch.backends.mps.is_available())
        except Exception:
            available["mps"] = False
    device = select_device()
    if device == "cuda" and torch is not None:
        try:
            device_name = torch.cuda.get_device_name(0)
        except Exception:
            device_name = "CUDA device"
    elif device == "mps":
        device_name = f"Apple Silicon GPU ({platform.machine()})"
    return {
        "device": device,
        "device_name": device_name,
        "available": available,
        "torch_version": torch_version,
        "torch_installed": torch is not None,
        "cpu_count": os.cpu_count(),
        "memory_total_bytes": _memory_total_bytes(),
        "platform": platform.platform(),
        "python_version": platform.python_version(),
        "forced_device": os.environ.get(DEVICE_ENV) or None,
    }


def select_device(prefer: str | None = None) -> str:
    """Pick the best available device. ``REEFCHRONICLE_DEVICE`` forces one."""
    forced = prefer or os.environ.get(DEVICE_ENV)
    torch = torch_module()
    if torch is None:
        return "cpu"
    cuda = False
    mps = False
    with contextlib.suppress(Exception):
        cuda = bool(torch.cuda.is_available())
    with contextlib.suppress(Exception):
        mps = bool(torch.backends.mps.is_available())
    if forced in {"cuda", "mps", "cpu"}:
        if forced == "cuda" and cuda:
            return "cuda"
        if forced == "mps" and mps:
            return "mps"
        return "cpu"
    if cuda:
        return "cuda"
    if mps:
        return "mps"
    return "cpu"


def is_accelerator_error(exc: BaseException) -> bool:
    """Whether an exception looks like a device/out-of-memory failure worth retrying on CPU."""
    text = f"{type(exc).__name__}: {exc}".lower()
    markers = (
        "out of memory",
        "mps backend",
        "cuda error",
        "cudnn",
        "device-side assert",
        "mps_",
        "metal",
        "not implemented for 'mps'",
        "not currently implemented for the mps device",
    )
    return any(m in text for m in markers)


def empty_cache(device: str) -> None:
    torch = torch_module()
    if torch is None:
        return
    try:
        if device == "cuda":
            torch.cuda.empty_cache()
        elif device == "mps":
            torch.mps.empty_cache()
    except Exception:
        pass
