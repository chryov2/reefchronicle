"""Possible-bleaching suggestions for hard-coral tracks (ADR 0017).

A linear probe on BioCLIP 2 image features: ``data/bleaching_probe.json`` holds 768 weights,
a bias and the threshold, trained by ``scripts/bleaching/train.py`` on labelled photos listed in
``scripts/bleaching/manifest.json``. Scores are not calibrated probabilities. Every result is a
suggestion (``AI_UNVERIFIED``) that a person accepts or ignores.
"""

from __future__ import annotations

import json
from collections.abc import Iterable
from functools import lru_cache
from importlib import resources
from typing import Any

import numpy as np

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters._torch_common import (
    TorchAdapterBase,
    require_torch,
    to_pil,
    wrap_accelerator_errors,
)
from reefchronicle_worker.adapters.base import AdapterInfo, ConditionAssessment, ConditionAssessor
from reefchronicle_worker.adapters.bioclip import load_open_clip, release_open_clip

# Trained on stony (hard) corals only; soft corals, sea fans and anemones are not judged.
HARD_CORAL_CATEGORIES = frozenset(
    {"coral", "hard coral", "branching coral", "massive coral", "plate coral"}
)


@lru_cache(maxsize=1)
def load_probe() -> dict[str, Any]:
    raw = resources.files("reefchronicle_worker").joinpath("data/bleaching_probe.json")
    return json.loads(raw.read_text("utf-8"))


def probe_or_none() -> dict[str, Any] | None:
    try:
        return load_probe()
    except (OSError, ValueError):
        return None


class BioClip2BleachingAssessor(TorchAdapterBase, ConditionAssessor):
    id = "bioclip-2-bleaching"
    model_id = "bioclip-2"

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.preprocess = None

    def ready(self) -> tuple[bool, str | None]:
        if probe_or_none() is None:
            return False, "data/bleaching_probe.json is missing or unreadable"
        return super().ready()

    def info(self) -> AdapterInfo:
        probe = probe_or_none() or {
            "backbone": "imageomics/bioclip-2",
            "version": None,
            "threshold": None,
        }
        spec = models.get(self.model_id)
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="BioCLIP 2 bleaching probe",
            checkpoint=f"{probe['backbone']} + data/bleaching_probe.json",
            version=probe["version"],
            device=self.device,
            mock=False,
            params={"threshold": probe["threshold"], "categories": sorted(HARD_CORAL_CATEGORIES)},
            license=spec.license if spec else None,
        )

    def applies_to(self, category: str | None) -> bool:
        return (category or "").strip().lower() in HARD_CORAL_CATEGORIES

    def load(self) -> None:
        if self._loaded:
            return
        self._torch = require_torch()
        self.model, self.preprocess, _ = load_open_clip(self.spec().repo_id, self.device)
        self._loaded = True

    def unload(self) -> None:
        if self.model is not None:
            release_open_clip(self.spec().repo_id, self.device)
        self.model = None
        self.preprocess = None
        super().unload()
        hardware.empty_cache(self.device)

    def assess(
        self, crops: Iterable[np.ndarray], category: str | None = None
    ) -> ConditionAssessment:
        self.load()
        crops = [c for c in crops if c is not None and c.size > 0]
        if not crops:
            return ConditionAssessment(flags={})
        try:
            return self._assess(crops)
        except Exception as exc:
            if wrap_accelerator_errors(exc) is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._assess(crops)

    def _assess(self, crops: list[np.ndarray]) -> ConditionAssessment:
        torch = self._torch
        probe = load_probe()
        images = torch.stack([self.preprocess(to_pil(c)) for c in crops]).to(self.device)
        with torch.no_grad():
            feats = self.model.encode_image(images).float()
        feats = (feats / feats.norm(dim=-1, keepdim=True)).cpu().numpy()
        score = bleaching_score(feats, probe)
        threshold = float(probe["threshold"])
        return ConditionAssessment(
            flags={
                "possible_bleaching": {
                    "score": round(score, 4),
                    "flag": score >= threshold,
                    "threshold": threshold,
                }
            },
            extra={"probe_version": probe["version"], "crop_count": len(crops)},
        )


def bleaching_score(features: np.ndarray, probe: dict[str, Any]) -> float:
    """Mean probe logit over L2-normalised crop features, squashed to 0..1."""
    w = np.asarray(probe["weights"], dtype=np.float32)
    logits = features @ w * float(probe["scale"]) + float(probe["bias"])
    return float(1.0 / (1.0 + np.exp(-float(np.mean(logits)))))
