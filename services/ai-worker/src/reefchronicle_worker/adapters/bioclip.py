"""BioCLIP and BioCLIP 2 zero-shot taxonomy classifiers (open_clip).

Candidates come from the curated taxon list; prompts use the full taxonomic string that
BioCLIP was trained with. Scores are softmaxed similarities, aggregated per rank, and the
displayed name stops at the most specific confident rank. ``calibrated`` is always false.
"""

from __future__ import annotations

import os
from collections.abc import Iterable

import numpy as np

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters._torch_common import (
    TorchAdapterBase,
    require_torch,
    to_pil,
    wrap_accelerator_errors,
)
from reefchronicle_worker.adapters.base import AdapterInfo, Identification, TaxonomyClassifier
from reefchronicle_worker.taxonomy import RANKS, Taxon, aggregate_ranks, load_taxa

_SHARED: dict[tuple[str, str], tuple] = {}


def load_open_clip(repo_id: str, device: str) -> tuple:
    """(model, preprocess, tokenizer) for an installed open_clip checkpoint, loaded once per
    process and device. Never downloads (``HF_HUB_OFFLINE``)."""
    key = (repo_id, device)
    if key in _SHARED:
        return _SHARED[key]
    import open_clip

    models.configure_environment()
    previous = os.environ.get("HF_HUB_OFFLINE")
    os.environ["HF_HUB_OFFLINE"] = "1"  # never download implicitly
    try:
        model, _, preprocess = open_clip.create_model_and_transforms(
            f"hf-hub:{repo_id}", cache_dir=str(models.hub_cache_dir()), device="cpu"
        )
        tokenizer = open_clip.get_tokenizer(
            f"hf-hub:{repo_id}", cache_dir=str(models.hub_cache_dir())
        )
    finally:
        if previous is None:
            os.environ.pop("HF_HUB_OFFLINE", None)
        else:
            os.environ["HF_HUB_OFFLINE"] = previous
    model.to(device).eval()
    _SHARED[key] = (model, preprocess, tokenizer)
    return _SHARED[key]


def release_open_clip(repo_id: str, device: str) -> None:
    _SHARED.pop((repo_id, device), None)


def taxonomic_prompt(taxon: Taxon) -> str:
    parts = [taxon.name_at(r) for r in RANKS if taxon.name_at(r)]
    text = " ".join(parts)
    if taxon.common_name:
        text += f" with common name {taxon.common_name}"
    return f"a photo of {text}."


class BioClipClassifier(TorchAdapterBase, TaxonomyClassifier):
    """BioCLIP (ViT-B/16, TreeOfLife-10M)."""

    id = "bioclip"
    model_id = "bioclip"
    family = "BioCLIP"
    temperature = 1.0

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.preprocess = None
        self.tokenizer = None
        self._text_cache: dict[tuple[str, ...], object] = {}

    def info(self) -> AdapterInfo:
        spec = models.get(self.model_id)
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family=self.family,
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"prompt": "taxonomic string", "temperature": self.temperature},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        self.model, self.preprocess, self.tokenizer = load_open_clip(
            self.spec().repo_id, self.device
        )
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        if self.model is not None:
            release_open_clip(self.spec().repo_id, self.device)
        self.model = None
        self.preprocess = None
        self.tokenizer = None
        self._text_cache.clear()
        super().unload()
        hardware.empty_cache(self.device)

    def _text_features(self, taxa: tuple[Taxon, ...]):
        torch = self._torch
        key = tuple(t.scientific_name for t in taxa)
        cached = self._text_cache.get(key)
        if cached is not None:
            return cached
        prompts = [taxonomic_prompt(t) for t in taxa]
        feats = []
        for i in range(0, len(prompts), 64):
            tokens = self.tokenizer(prompts[i : i + 64]).to(self.device)
            with torch.no_grad():
                f = self.model.encode_text(tokens).float()
            feats.append(f / f.norm(dim=-1, keepdim=True))
        result = torch.cat(feats, dim=0)
        self._text_cache[key] = result
        return result

    def classify(self, crops: Iterable[np.ndarray], category: str | None = None) -> Identification:
        self.load()
        crops = [c for c in crops if c is not None and c.size > 0]
        taxa = load_taxa().by_category(category)
        if not crops:
            return _empty(taxa)
        try:
            return self._classify(crops, taxa)
        except Exception as exc:
            if wrap_accelerator_errors(exc) is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._classify(crops, taxa)

    def _classify(self, crops: list[np.ndarray], taxa: tuple[Taxon, ...]) -> Identification:
        torch = self._torch
        text = self._text_features(taxa)
        images = torch.stack([self.preprocess(to_pil(c)) for c in crops]).to(self.device)
        with torch.no_grad():
            img = self.model.encode_image(images).float()
        img = img / img.norm(dim=-1, keepdim=True)
        scale = float(getattr(self.model, "logit_scale", torch.tensor(4.6052)).exp().item())
        logits = (scale * img @ text.T) / self.temperature
        probs = logits.softmax(dim=-1).mean(dim=0).cpu().numpy().tolist()
        result = aggregate_ranks(list(zip(taxa, probs, strict=True)))
        return Identification(
            ranks=result["ranks"],
            display_name=result["display_name"],
            display_rank=result["display_rank"],
            alternatives=result["alternatives"],
            frames_used=[],
            calibrated=False,
            extra={
                "top_candidate": result["top_candidate"],
                "common_name": result["common_name"],
                "aphia_id": result["aphia_id"],
                "thresholds": result["thresholds"],
                "candidate_count": len(taxa),
            },
        )


class BioClip2Classifier(BioClipClassifier):
    """BioCLIP 2 (ViT-L/14, TreeOfLife-200M), the default classifier (ADR 0016). Same prompts
    and rank aggregation as BioCLIP; larger and about 2x slower per crop."""

    id = "bioclip-2"
    model_id = "bioclip-2"
    family = "BioCLIP 2"


def _empty(taxa) -> Identification:
    return Identification(
        ranks={},
        display_name="Unidentified",
        display_rank=None,
        alternatives=[],
        frames_used=[],
        calibrated=False,
        extra={"candidate_count": len(taxa), "reason": "no crops"},
    )
