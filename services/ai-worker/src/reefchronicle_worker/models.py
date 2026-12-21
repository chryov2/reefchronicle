"""Model catalogue and explicit installation.

Weights are never downloaded implicitly: adapters load with ``local_files_only=True`` and
raise ``AdapterUnavailable`` until the user runs ``models.install`` (bounded by the
catalogue's declared size). Everything lives under ``REEFCHRONICLE_MODELS_DIR`` which also
becomes ``HF_HOME`` so no other cache is touched.
"""

from __future__ import annotations

import os
import platform
import shutil
import threading
import time
from collections.abc import Callable
from dataclasses import asdict, dataclass, field
from pathlib import Path
from typing import Any

MODELS_DIR_ENV = "REEFCHRONICLE_MODELS_DIR"


def default_models_dir() -> Path:
    if platform.system() == "Darwin":
        return (
            Path.home() / "Library" / "Application Support" / "org.reefchronicle.desktop" / "models"
        )
    if platform.system() == "Windows":
        base = os.environ.get("LOCALAPPDATA") or str(Path.home() / "AppData" / "Local")
        return Path(base) / "org.reefchronicle.desktop" / "models"
    xdg = os.environ.get("XDG_DATA_HOME") or str(Path.home() / ".local" / "share")
    return Path(xdg) / "reefchronicle" / "models"


def models_dir() -> Path:
    raw = os.environ.get(MODELS_DIR_ENV)
    path = Path(raw).expanduser() if raw else default_models_dir()
    return path


def hub_cache_dir() -> Path:
    return models_dir() / "hub"


def configure_environment() -> None:
    """Point every Hugging Face library at the worker's models directory."""
    root = models_dir()
    os.environ[MODELS_DIR_ENV] = str(root)
    os.environ.setdefault("HF_HOME", str(root))
    os.environ.setdefault("HF_HUB_CACHE", str(hub_cache_dir()))
    os.environ.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
    os.environ.setdefault("TOKENIZERS_PARALLELISM", "false")


@dataclass(frozen=True)
class ModelSpec:
    id: str
    role: str
    family: str
    repo_id: str
    revision: str | None
    license: str
    source_url: str
    size_bytes: int
    description: str
    allow_patterns: tuple[str, ...] = ("*.json", "*.safetensors", "*.txt", "*.model", "*.py")
    key_files: tuple[str, ...] = ("config.json",)
    extras: dict[str, Any] = field(default_factory=dict)

    @property
    def cache_folder(self) -> Path:
        return hub_cache_dir() / f"models--{self.repo_id.replace('/', '--')}"

    def snapshot_path(self) -> Path | None:
        snapshots = self.cache_folder / "snapshots"
        if not snapshots.is_dir():
            return None
        for snap in sorted(snapshots.iterdir(), key=lambda p: p.stat().st_mtime, reverse=True):
            if all((snap / key).exists() for key in self.key_files):
                return snap
        return None

    def installed(self) -> bool:
        return self.snapshot_path() is not None

    def to_dict(self) -> dict[str, Any]:
        data = asdict(self)
        data["installed"] = self.installed()
        snap = self.snapshot_path()
        data["path"] = str(snap) if snap else None
        data["allow_patterns"] = list(self.allow_patterns)
        data["key_files"] = list(self.key_files)
        return data


MB = 1024 * 1024

CATALOGUE: tuple[ModelSpec, ...] = (
    ModelSpec(
        id="grounding-dino-tiny",
        role="detector",
        family="Grounding DINO",
        repo_id="IDEA-Research/grounding-dino-tiny",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/IDEA-Research/grounding-dino-tiny",
        size_bytes=700 * MB,
        description="Open-vocabulary detector (Swin-T backbone). Text prompts → boxes.",
        key_files=("config.json", "model.safetensors"),
    ),
    ModelSpec(
        id="owlv2-base",
        role="detector",
        family="OWLv2",
        repo_id="google/owlv2-base-patch16-ensemble",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/google/owlv2-base-patch16-ensemble",
        size_bytes=620 * MB,
        description="Open-vocabulary detector (ViT-B/16). Alternative to Grounding DINO.",
        key_files=("config.json", "model.safetensors"),
    ),
    ModelSpec(
        id="sam2.1-hiera-tiny",
        role="segmenter",
        family="SAM 2.1",
        repo_id="facebook/sam2.1-hiera-tiny",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/facebook/sam2.1-hiera-tiny",
        size_bytes=160 * MB,
        description="Promptable image segmentation and video mask propagation (Hiera-T).",
        key_files=("config.json", "model.safetensors"),
        extras={"also_role": "tracker"},
    ),
    ModelSpec(
        id="sam2.1-hiera-small",
        role="tracker",
        family="SAM 2.1",
        repo_id="facebook/sam2.1-hiera-small",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/facebook/sam2.1-hiera-small",
        size_bytes=190 * MB,
        description=(
            "Steadier video outlines (Hiera-S). Recommended: used instead of tiny when "
            "installed; about 1.2x the tracking time."
        ),
        key_files=("config.json", "model.safetensors"),
    ),
    ModelSpec(
        id="sam2.1-hiera-base-plus",
        role="tracker",
        family="SAM 2.1",
        repo_id="facebook/sam2.1-hiera-base-plus",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/facebook/sam2.1-hiera-base-plus",
        size_bytes=330 * MB,
        description=(
            "Steadiest video outlines (Hiera-B+). Used instead of the smaller ones when "
            "installed; about 1.5x the tracking time."
        ),
        key_files=("config.json", "model.safetensors"),
    ),
    ModelSpec(
        id="dinov2-small",
        role="embedding_extractor",
        family="DINOv2",
        repo_id="facebook/dinov2-small",
        revision=None,
        license="Apache-2.0",
        source_url="https://huggingface.co/facebook/dinov2-small",
        size_bytes=90 * MB,
        description="Self-supervised ViT-S/14 features for visual similarity.",
        key_files=("config.json", "model.safetensors"),
    ),
    ModelSpec(
        id="bioclip",
        role="taxonomy_classifier",
        family="BioCLIP",
        repo_id="imageomics/bioclip",
        revision=None,
        license="MIT",
        source_url="https://huggingface.co/imageomics/bioclip",
        size_bytes=600 * MB,
        description="CLIP ViT-B/16 trained on TreeOfLife-10M; zero-shot taxonomy by taxon name.",
        allow_patterns=("*.json", "*.bin", "*.safetensors", "*.txt"),
        key_files=("open_clip_config.json",),
        extras={"open_clip": True},
    ),
    ModelSpec(
        id="bioclip-2",
        role="taxonomy_classifier",
        family="BioCLIP 2",
        repo_id="imageomics/bioclip-2",
        revision=None,
        license="MIT",
        source_url="https://huggingface.co/imageomics/bioclip-2",
        size_bytes=1640 * MB,
        description="CLIP ViT-L/14 trained on TreeOfLife-200M; zero-shot taxonomy by taxon name.",
        # The repository ships the same weights twice; open_clip prefers the safetensors copy.
        allow_patterns=("*.json", "*.txt", "open_clip_model.safetensors"),
        key_files=("open_clip_config.json", "open_clip_model.safetensors"),
        extras={"open_clip": True},
    ),
    ModelSpec(
        id="clip-vit-b-32",
        role="taxonomy_classifier",
        family="CLIP",
        repo_id="openai/clip-vit-base-patch32",
        revision=None,
        license="MIT",
        source_url="https://huggingface.co/openai/clip-vit-base-patch32",
        size_bytes=610 * MB,
        description="General CLIP ViT-B/32; fallback zero-shot classifier.",
        # This repository ships PyTorch weights only as pytorch_model.bin.
        allow_patterns=("*.json", "*.txt", "pytorch_model.bin"),
        key_files=("config.json", "pytorch_model.bin"),
    ),
)

BY_ID: dict[str, ModelSpec] = {m.id: m for m in CATALOGUE}


def catalogue() -> list[dict[str, Any]]:
    return [m.to_dict() for m in CATALOGUE]


def get(model_id: str) -> ModelSpec | None:
    return BY_ID.get(model_id)


def _dir_size(path: Path) -> int:
    """Bytes on disk under ``path``, counting each inode once (snapshots may hard-link blobs)."""
    total = 0
    seen: set[tuple[int, int]] = set()
    if not path.exists():
        return 0
    for p in path.rglob("*"):
        try:
            st = p.stat()
        except OSError:
            continue
        if not p.is_file():
            continue
        key = (st.st_dev, st.st_ino)
        if key in seen:
            continue
        seen.add(key)
        total += st.st_size
    return total


def install(
    spec: ModelSpec,
    progress: Callable[[float, str], None] | None = None,
    should_cancel: Callable[[], bool] | None = None,
) -> Path:
    """Download the snapshot into the worker's hub cache (bounded by ``size_bytes``)."""
    configure_environment()
    try:
        from huggingface_hub import snapshot_download
    except ImportError as exc:
        raise RuntimeError(
            "huggingface_hub is not installed; run `uv sync --extra ml` in services/ai-worker"
        ) from exc

    hub_cache_dir().mkdir(parents=True, exist_ok=True)
    result: dict[str, Any] = {}

    def run() -> None:
        try:
            result["path"] = snapshot_download(
                repo_id=spec.repo_id,
                revision=spec.revision,
                cache_dir=str(hub_cache_dir()),
                allow_patterns=list(spec.allow_patterns),
                max_workers=4,
            )
        except BaseException as exc:
            result["error"] = exc

    thread = threading.Thread(target=run, name=f"install-{spec.id}", daemon=True)
    thread.start()
    budget = spec.size_bytes * 1.5  # tolerate catalogue drift, but never unbounded
    while thread.is_alive():
        thread.join(0.5)
        done = _dir_size(spec.cache_folder)
        if progress:
            progress(min(done / spec.size_bytes, 0.99), f"downloading {spec.repo_id}")
        if done > budget:
            raise RuntimeError(
                f"download of {spec.repo_id} exceeded its declared size budget "
                f"({done} > {int(budget)} bytes); aborting"
            )
        if should_cancel and should_cancel():
            # snapshot_download cannot be interrupted cleanly; drop partial blobs.
            raise InterruptedError("model installation cancelled")
    if "error" in result:
        raise RuntimeError(f"download failed: {result['error']}") from result["error"]
    if progress:
        progress(1.0, "installed")
    snap = spec.snapshot_path()
    if snap is None:
        raise RuntimeError(f"download finished but key files {spec.key_files} are missing")
    return snap


def uninstall(spec: ModelSpec) -> None:
    if spec.cache_folder.exists():
        shutil.rmtree(spec.cache_folder)


def wait_for_dir(path: Path, timeout_s: float = 5.0) -> bool:
    deadline = time.time() + timeout_s
    while time.time() < deadline:
        if path.exists():
            return True
        time.sleep(0.05)
    return path.exists()
