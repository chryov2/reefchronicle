import os
import sys
from pathlib import Path
from types import SimpleNamespace

import pytest

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters.registry import ROLES, AdapterRegistry


def test_catalogue_entries_are_documented_and_bounded():
    entries = models.catalogue()
    ids = [m["id"] for m in entries]
    assert len(ids) == len(set(ids))
    roles = {m["role"] for m in entries}
    assert {"detector", "segmenter", "embedding_extractor", "taxonomy_classifier"} <= roles
    for m in entries:
        assert m["license"] in {"Apache-2.0", "MIT"}
        assert m["source_url"].startswith("https://huggingface.co/")
        assert 0 < m["size_bytes"] < 2 * 1024**3  # every download is bounded
        assert m["key_files"]


def test_models_dir_env_override_and_installed_detection(monkeypatch, tmp_path):
    monkeypatch.setenv(models.MODELS_DIR_ENV, str(tmp_path / "m"))
    assert models.models_dir() == tmp_path / "m"
    spec = models.get("dinov2-small")
    assert spec is not None and not spec.installed()
    # Fake a complete snapshot.
    snap = spec.cache_folder / "snapshots" / "abc"
    snap.mkdir(parents=True)
    for key in spec.key_files:
        (snap / key).write_text("{}")
    assert spec.installed() and spec.snapshot_path() == snap
    assert spec.to_dict()["path"] == str(snap)
    assert models.get("nope") is None


def test_open_clip_models_load_from_the_installed_folder_not_the_hub(monkeypatch, tmp_path):
    from reefchronicle_worker.adapters import bioclip

    monkeypatch.setenv(models.MODELS_DIR_ENV, str(tmp_path))
    monkeypatch.setattr(bioclip, "_SHARED", {})
    asked: list[str] = []
    model = SimpleNamespace(to=lambda _device: SimpleNamespace(eval=lambda: None))

    def create(name, **_kw):
        asked.append(name)
        return model, None, "preprocess"

    fake = SimpleNamespace(
        create_model_and_transforms=create,
        get_tokenizer=lambda name, **_kw: asked.append(name),
    )
    monkeypatch.setitem(sys.modules, "open_clip", fake)
    spec = models.get("bioclip-2")
    with pytest.raises(FileNotFoundError):
        bioclip.load_open_clip(spec.repo_id, "cpu")
    assert asked == []

    snap = spec.cache_folder / "snapshots" / "abc"
    snap.mkdir(parents=True)
    for key in spec.key_files:
        (snap / key).write_text("{}")
    bioclip.load_open_clip(spec.repo_id, "cpu")
    assert asked == [f"local-dir:{snap}"] * 2


def test_default_models_dir_is_per_user(monkeypatch):
    monkeypatch.delenv(models.MODELS_DIR_ENV, raising=False)
    path = models.default_models_dir()
    assert str(Path.home()) in str(path)
    assert path.name == "models"


def test_hardware_info_without_torch(monkeypatch):
    hardware.torch_module.cache_clear()
    monkeypatch.setattr(hardware, "torch_module", lambda: None)
    info = hardware.info()
    assert info["device"] == "cpu"
    assert info["torch_installed"] is False
    assert info["available"] == {"cuda": False, "mps": False, "cpu": True}
    assert info["cpu_count"] == os.cpu_count()
    assert hardware.select_device("mps") == "cpu"


def test_accelerator_error_detection():
    assert hardware.is_accelerator_error(RuntimeError("MPS backend out of memory"))
    assert hardware.is_accelerator_error(RuntimeError("CUDA error: device-side assert triggered"))
    assert not hardware.is_accelerator_error(ValueError("bad box"))


def test_registry_auto_falls_back_to_mock_without_weights(mock_env, monkeypatch):
    # Clear forced adapter ids so `auto` resolution is exercised with an empty models dir.
    for role in ROLES:
        monkeypatch.delenv(f"REEFCHRONICLE_ADAPTER_{role.upper()}", raising=False)
    registry = AdapterRegistry()
    described = registry.describe()
    for role in ("detector", "segmenter", "taxonomy_classifier", "embedding_extractor"):
        assert described[role]["ready"] is True
        assert described[role]["id"] == "mock"
        assert described[role]["mock"] is True
        assert described[role]["reason"]  # explains why real adapters were skipped
    assert described["reidentifier"]["id"] == "rule-based"
    assert described["tracker"]["id"] in {"opencv-flow", "mock"}
    assert registry.mock_only() is True


def test_registry_explicit_unknown_or_unready_adapter(mock_env):
    from reefchronicle_worker.adapters.base import AdapterUnavailable

    registry = AdapterRegistry()
    with pytest.raises(AdapterUnavailable):
        registry.resolve("detector", "does-not-exist")
    with pytest.raises(AdapterUnavailable):
        registry.resolve("segmenter", "sam2")  # weights absent in the temp models dir
    info = registry.resolve("detector", "mock").adapter.info().to_dict()
    assert info["mock"] is True and info["role"] == "detector" and info["family"]


def test_bioclip_2_is_the_default_classifier(monkeypatch, tmp_path):
    monkeypatch.setenv(models.MODELS_DIR_ENV, str(tmp_path / "m"))
    spec = models.get("bioclip-2")
    assert spec is not None and spec.repo_id == "imageomics/bioclip-2"
    assert spec.role == "taxonomy_classifier" and spec.license == "MIT"
    # Only the safetensors copy of the weights is downloaded, never the duplicate .bin.
    assert "open_clip_model.safetensors" in spec.allow_patterns
    assert not any(p.endswith(".bin") for p in spec.allow_patterns)

    registry = AdapterRegistry()
    ids = registry.ids("taxonomy_classifier")
    assert ids[0] == "bioclip-2" and "bioclip" in ids  # BioCLIP remains the fallback
    info = registry.instance("taxonomy_classifier", "bioclip-2").info()
    assert info.id == "bioclip-2" and info.family == "BioCLIP 2" and not info.mock
    ok, reason = registry.instance("taxonomy_classifier", "bioclip-2").ready()
    assert not ok and reason  # not installed in the empty models dir


def test_the_largest_installed_tracker_is_used(monkeypatch, tmp_path):
    monkeypatch.setenv(models.MODELS_DIR_ENV, str(tmp_path / "m"))
    monkeypatch.delenv("REEFCHRONICLE_ADAPTER_TRACKER", raising=False)
    monkeypatch.setattr(hardware, "ml_available", lambda: True)

    def install(model_id):
        spec = models.get(model_id)
        assert spec is not None and spec.license == "Apache-2.0"
        snap = spec.cache_folder / "snapshots" / "abc"
        snap.mkdir(parents=True)
        for key in spec.key_files:
            (snap / key).write_text("{}")

    install("sam2.1-hiera-tiny")
    assert AdapterRegistry().resolve("tracker").adapter.id == "sam2-video"
    install("sam2.1-hiera-small")
    assert AdapterRegistry().resolve("tracker").adapter.id == "sam2-video-small"
    install("sam2.1-hiera-base-plus")
    resolved = AdapterRegistry().resolve("tracker")
    assert resolved.adapter.id == "sam2-video-base-plus"
    assert resolved.adapter.info().checkpoint == "facebook/sam2.1-hiera-base-plus"
