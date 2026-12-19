"""DINOv2 visual embeddings for similarity and re-identification."""

from __future__ import annotations

from collections.abc import Iterable

import numpy as np

from reefchronicle_worker import hardware
from reefchronicle_worker.adapters._torch_common import (
    TorchAdapterBase,
    require_torch,
    to_pil,
    wrap_accelerator_errors,
)
from reefchronicle_worker.adapters.base import AdapterInfo, EmbeddingExtractor


class DinoV2Embedder(TorchAdapterBase, EmbeddingExtractor):
    id = "dinov2"
    model_id = "dinov2-small"
    dim = 384

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None

    def info(self) -> AdapterInfo:
        spec = self.spec() if self.ready()[0] else None
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="DINOv2",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"dim": self.dim, "pooling": "cls+mean-patch"},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import AutoImageProcessor, AutoModel

        path = self.snapshot()
        self.processor = AutoImageProcessor.from_pretrained(path, local_files_only=True)
        self.model = AutoModel.from_pretrained(path, local_files_only=True)
        self.model.to(self.device).eval()
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        self.model = None
        self.processor = None
        super().unload()
        hardware.empty_cache(self.device)

    def embed(self, crops: Iterable[np.ndarray]) -> np.ndarray:
        self.load()
        crops = [c for c in crops if c is not None and c.size > 0]
        if not crops:
            return np.zeros(self.dim, dtype=np.float32)
        try:
            return self._embed(crops)
        except Exception as exc:
            if wrap_accelerator_errors(exc) is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._embed(crops)

    def _embed(self, crops: list[np.ndarray]) -> np.ndarray:
        torch = self._torch
        assert self.model is not None and self.processor is not None
        feats = []
        for i in range(0, len(crops), 8):
            batch = [to_pil(c) for c in crops[i : i + 8]]
            inputs = self.processor(images=batch, return_tensors="pt").to(self.device)
            with torch.no_grad():
                out = self.model(**inputs)
            hidden = out.last_hidden_state.float()
            cls = hidden[:, 0]
            patch = hidden[:, 1:].mean(dim=1)
            feats.append(torch.cat([cls, patch], dim=-1).cpu())
        emb = torch.cat(feats, dim=0).mean(dim=0)
        # Reduce cls+patch (2D) to the declared dim by averaging the two halves.
        emb = (emb[: self.dim] + emb[self.dim :]) / 2 if emb.numel() == 2 * self.dim else emb
        emb = emb / (emb.norm() + 1e-8)
        return emb.numpy().astype(np.float32)
