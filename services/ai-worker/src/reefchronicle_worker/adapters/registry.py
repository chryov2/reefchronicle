"""Adapter selection.

Each role resolves to one adapter id. Selection order per role:

1. ``REEFCHRONICLE_ADAPTER_<ROLE>`` environment variable (e.g. ``…_DETECTOR=owlv2``)
2. per-job override (``params.detector`` etc.)
3. ``auto``: the first real adapter whose dependencies and weights are available,
   otherwise the mock.

Real adapters are imported lazily so the worker starts without ML dependencies.
"""

from __future__ import annotations

import logging
import os
from collections.abc import Callable
from dataclasses import dataclass
from typing import Any

from reefchronicle_worker import hardware
from reefchronicle_worker.adapters import mock
from reefchronicle_worker.adapters.base import Adapter, AdapterUnavailable
from reefchronicle_worker.adapters.reid import RuleBasedReIdentifier

log = logging.getLogger("reefchronicle_worker.adapters")

ROLES = (
    "detector",
    "segmenter",
    "tracker",
    "taxonomy_classifier",
    "embedding_extractor",
    "reidentifier",
    "condition_assessor",
)

Factory = Callable[[], Adapter]


def _lazy(module: str, cls: str) -> Factory:
    def make() -> Adapter:
        import importlib

        mod = importlib.import_module(f"reefchronicle_worker.adapters.{module}")
        return getattr(mod, cls)()

    return make


# Ordered: preferred real adapters first, mock last.
FACTORIES: dict[str, dict[str, Factory]] = {
    "detector": {
        # OWLv2 first: with ~20 categories in one prompt it gave cleaner, better-separated
        # labels than Grounding DINO tiny on reef footage and ran faster on MPS.
        "owlv2": _lazy("owlv2", "OwlV2Detector"),
        "grounding-dino": _lazy("grounding_dino", "GroundingDinoDetector"),
        "mock": mock.MockDetector,
    },
    "segmenter": {
        "sam2": _lazy("sam2", "Sam2Segmenter"),
        "mock": mock.MockSegmenter,
    },
    "tracker": {
        # The largest installed SAM 2.1 wins: on the bannerfish clip Hiera-S and Hiera-B+
        # cut wrong outlines from 11 to 8 and 7 and dropped a stray open-water outline, for
        # about 1.2x and 1.5x the tracking time of tiny (docs/ai/models.md).
        "sam2-video-base-plus": _lazy("sam2", "Sam2BasePlusVideoTracker"),
        "sam2-video-small": _lazy("sam2", "Sam2SmallVideoTracker"),
        "sam2-video": _lazy("sam2", "Sam2VideoTracker"),
        "opencv-flow": _lazy("opencv_tracker", "FlowBoxTracker"),
        "mock": mock.MockTracker,
    },
    "taxonomy_classifier": {
        # BioCLIP 2 first: on 261 labelled coral photos its displayed names were right about
        # twice as often as BioCLIP's (ADR 0016, docs/ai/models.md).
        "bioclip-2": _lazy("bioclip", "BioClip2Classifier"),
        "bioclip": _lazy("bioclip", "BioClipClassifier"),
        "clip": _lazy("clip_classifier", "ClipClassifier"),
        "mock": mock.MockTaxonomyClassifier,
    },
    "embedding_extractor": {
        "dinov2": _lazy("dinov2", "DinoV2Embedder"),
        "mock": mock.MockEmbeddingExtractor,
    },
    "reidentifier": {
        "rule-based": RuleBasedReIdentifier,
    },
    "condition_assessor": {
        # Possible bleaching on hard-coral tracks (ADR 0017). Needs BioCLIP 2 installed.
        "bioclip-2-bleaching": _lazy("bleaching", "BioClip2BleachingAssessor"),
        "mock": mock.MockConditionAssessor,
    },
}


def env_override(role: str) -> str | None:
    value = os.environ.get(f"REEFCHRONICLE_ADAPTER_{role.upper()}")
    return value.strip() if value else None


@dataclass
class Resolved:
    role: str
    adapter: Adapter
    requested: str
    fallback_reason: str | None = None


class AdapterRegistry:
    """Caches adapter instances for the lifetime of the worker process."""

    def __init__(self) -> None:
        self._instances: dict[tuple[str, str], Adapter] = {}

    def ids(self, role: str) -> list[str]:
        return list(FACTORIES[role].keys())

    def instance(self, role: str, adapter_id: str) -> Adapter:
        key = (role, adapter_id)
        if key not in self._instances:
            factory = FACTORIES[role].get(adapter_id)
            if factory is None:
                raise AdapterUnavailable(f"unknown {role} adapter {adapter_id!r}")
            self._instances[key] = factory()
        return self._instances[key]

    def resolve(self, role: str, requested: str | None = None) -> Resolved:
        wanted = requested or env_override(role) or "auto"
        if wanted != "auto":
            adapter = self.instance(role, wanted)
            ok, reason = adapter.ready()
            if not ok:
                raise AdapterUnavailable(
                    f"{role} adapter {wanted!r} is not ready: {reason}", wanted
                )
            return Resolved(role, adapter, wanted)
        reasons = []
        for adapter_id in self.ids(role):
            try:
                adapter = self.instance(role, adapter_id)
                ok, reason = adapter.ready()
            except Exception as exc:
                ok, reason = False, f"{type(exc).__name__}: {exc}"
            if ok:
                return Resolved(role, adapter, "auto", "; ".join(reasons) if reasons else None)
            reasons.append(f"{adapter_id}: {reason}")
        raise AdapterUnavailable(f"no {role} adapter available ({'; '.join(reasons)})")

    def describe(self) -> dict[str, Any]:
        out: dict[str, Any] = {}
        for role in ROLES:
            entry: dict[str, Any] = {"available": []}
            for adapter_id in self.ids(role):
                try:
                    adapter = self.instance(role, adapter_id)
                    ok, reason = adapter.ready()
                    info = adapter.info().to_dict()
                except Exception as exc:
                    ok, reason, info = False, f"{type(exc).__name__}: {exc}", {"id": adapter_id}
                entry["available"].append({**info, "ready": ok, "reason": reason})
            try:
                resolved = self.resolve(role)
                entry.update(
                    {
                        "id": resolved.adapter.id,
                        "mock": resolved.adapter.info().mock,
                        "ready": True,
                        "reason": resolved.fallback_reason,
                        "selection": resolved.requested,
                    }
                )
            except AdapterUnavailable as exc:
                entry.update({"id": None, "mock": None, "ready": False, "reason": str(exc)})
            out[role] = entry
        out["device"] = hardware.select_device()
        out["mock_only"] = not hardware.ml_available()
        return out

    def mock_only(self) -> bool:
        """True when any core role would currently run with a mock adapter."""
        for role in ("detector", "segmenter", "taxonomy_classifier", "embedding_extractor"):
            try:
                if self.resolve(role).adapter.info().mock:
                    return True
            except AdapterUnavailable:
                return True
        return False

    def unload_all(self) -> None:
        for adapter in self._instances.values():
            try:
                adapter.unload()
            except Exception:
                log.exception("unload failed for %s", adapter.id)
