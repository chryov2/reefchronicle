"""Coral condition assessor: interface, probe maths and the no-mock-in-real-runs rule."""

from __future__ import annotations

import numpy as np

from reefchronicle_worker.adapters import registry
from reefchronicle_worker.adapters.bleaching import (
    HARD_CORAL_CATEGORIES,
    bleaching_score,
    load_probe,
)
from reefchronicle_worker.adapters.mock import MockConditionAssessor
from reefchronicle_worker.jobs.analyze import _condition_assessor


def test_condition_assessor_role_prefers_the_probe_and_keeps_a_mock():
    ids = registry.AdapterRegistry().ids("condition_assessor")
    assert ids[0] == "bioclip-2-bleaching" and ids[-1] == "mock"
    assert "condition_assessor" in registry.ROLES


def test_probe_file_is_a_small_linear_head_on_bioclip_2():
    probe = load_probe()
    assert probe["backbone"] == "imageomics/bioclip-2"
    assert len(probe["weights"]) == 768
    assert 0.0 < probe["threshold"] < 1.0
    assert probe["training"]["bleached"] > 0 and probe["training"]["healthy"] > 0


def test_bleaching_score_is_the_sigmoid_of_the_mean_logit():
    probe = {"weights": [1.0, 0.0], "bias": 0.0, "scale": 10.0}
    feats = np.array([[0.2, 0.9], [-0.2, 0.9]], dtype=np.float32)
    assert bleaching_score(feats, probe) == 0.5
    assert bleaching_score(np.array([[0.5, 0.0]], dtype=np.float32), probe) > 0.99


def test_only_hard_corals_are_judged():
    assert {"hard coral", "branching coral"} <= HARD_CORAL_CATEGORIES
    assert "soft coral" not in HARD_CORAL_CATEGORIES and "sea fan" not in HARD_CORAL_CATEGORIES
    mock = MockConditionAssessor()
    assert mock.applies_to("hard coral") and not mock.applies_to("soft coral")
    white = np.full((32, 32, 3), 240, np.uint8)
    assert mock.assess([white]).flags["possible_bleaching"]["flag"] is True


class _Ctx:
    def __init__(self) -> None:
        self.registry = registry.AdapterRegistry()
        self.notes: list[str] = []


def test_real_runs_skip_condition_rather_than_use_the_mock(monkeypatch, tmp_path):
    monkeypatch.setenv("REEFCHRONICLE_MODELS_DIR", str(tmp_path / "models"))  # no BioCLIP 2
    ctx = _Ctx()
    assert _condition_assessor(ctx, {}, mock=False) is None
    assert "install bioclip-2" in ctx.notes[0]
    demo = _Ctx()
    assert _condition_assessor(demo, {}, mock=True).info().mock is True


def test_missing_probe_makes_the_adapter_unavailable_not_broken(monkeypatch) -> None:
    from reefchronicle_worker.adapters import bleaching

    def missing():
        raise FileNotFoundError("data/bleaching_probe.json")

    monkeypatch.setattr(bleaching, "load_probe", missing)
    a = bleaching.BioClip2BleachingAssessor(device="cpu")
    ok, reason = a.ready()
    assert not ok and "bleaching_probe.json" in reason
    assert a.info().id == "bioclip-2-bleaching"
