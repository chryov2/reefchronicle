"""General CLIP zero-shot classifier (fallback when neither BioCLIP model is installed)."""

from __future__ import annotations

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
from reefchronicle_worker.adapters.bioclip import _empty
from reefchronicle_worker.taxonomy import Taxon, aggregate_ranks, load_taxa


def prompt(taxon: Taxon) -> str:
    if taxon.common_name:
        return (
            f"an underwater photo of a {taxon.common_name} ({taxon.scientific_name}), "
            f"a kind of {taxon.category}"
        )
    return f"an underwater photo of {taxon.scientific_name}, a kind of {taxon.category}"


def _features(output):
    """transformers < 5 returns a tensor; >= 5 returns an output with projected pooler_output."""
    tensor = output if hasattr(output, "norm") else output.pooler_output
    return tensor.float()


class ClipClassifier(TorchAdapterBase, TaxonomyClassifier):
    id = "clip"
    model_id = "clip-vit-b-32"

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None
        self._text_cache: dict[tuple[str, ...], object] = {}

    def info(self) -> AdapterInfo:
        spec = models.get(self.model_id)
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="CLIP",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"prompt": "common name + scientific name"},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import CLIPModel, CLIPProcessor

        path = self.snapshot()
        self.processor = CLIPProcessor.from_pretrained(path, local_files_only=True)
        self.model = CLIPModel.from_pretrained(path, local_files_only=True)
        self.model.to(self.device).eval()
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        self.model = None
        self.processor = None
        self._text_cache.clear()
        super().unload()
        hardware.empty_cache(self.device)

    def _text_features(self, taxa: tuple[Taxon, ...]):
        torch = self._torch
        key = tuple(t.scientific_name for t in taxa)
        if key in self._text_cache:
            return self._text_cache[key]
        feats = []
        prompts = [prompt(t) for t in taxa]
        for i in range(0, len(prompts), 64):
            inputs = self.processor(
                text=prompts[i : i + 64], return_tensors="pt", padding=True, truncation=True
            ).to(self.device)
            with torch.no_grad():
                f = _features(self.model.get_text_features(**inputs))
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
        inputs = self.processor(images=[to_pil(c) for c in crops], return_tensors="pt").to(
            self.device
        )
        with torch.no_grad():
            img = _features(self.model.get_image_features(**inputs))
        img = img / img.norm(dim=-1, keepdim=True)
        scale = float(self.model.logit_scale.exp().item())
        probs = (scale * img @ text.T).softmax(dim=-1).mean(dim=0).cpu().numpy().tolist()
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
