"""OWLv2 open-vocabulary detector (alternative to Grounding DINO)."""

from __future__ import annotations

from collections.abc import Sequence

import numpy as np

from reefchronicle_worker import geometry, hardware
from reefchronicle_worker.adapters._torch_common import (
    TorchAdapterBase,
    require_torch,
    to_pil,
    wrap_accelerator_errors,
)
from reefchronicle_worker.adapters.base import AdapterInfo, Detection, Detector


class OwlV2Detector(TorchAdapterBase, Detector):
    id = "owlv2"
    model_id = "owlv2-base"

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None
        self.threshold = 0.2

    def info(self) -> AdapterInfo:
        spec = self.spec() if self.ready()[0] else None
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="OWLv2",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"threshold": self.threshold},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import Owlv2ForObjectDetection, Owlv2Processor

        path = self.snapshot()
        self.processor = Owlv2Processor.from_pretrained(path, local_files_only=True)
        self.model = Owlv2ForObjectDetection.from_pretrained(path, local_files_only=True)
        self.model.to(self.device).eval()
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        self.model = None
        self.processor = None
        super().unload()
        hardware.empty_cache(self.device)

    def detect(
        self,
        image: np.ndarray,
        categories: Sequence[str],
        t_s: float,
        frame_index: int,
        threshold: float = 0.25,
    ) -> list[Detection]:
        self.load()
        try:
            return self._detect(image, categories, t_s, frame_index, threshold)
        except Exception as exc:
            wrapped = wrap_accelerator_errors(exc)
            if wrapped is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._detect(image, categories, t_s, frame_index, threshold)

    def _detect(
        self,
        image: np.ndarray,
        categories: Sequence[str],
        t_s: float,
        frame_index: int,
        threshold: float,
    ) -> list[Detection]:
        torch = self._torch
        assert self.model is not None and self.processor is not None
        h, w = image.shape[:2]
        labels = [c.strip().lower() for c in categories if c.strip()] or ["marine animal"]
        queries = [[f"a photo of a {lab}" for lab in labels]]
        pil = to_pil(image)
        inputs = self.processor(text=queries, images=pil, return_tensors="pt").to(self.device)
        with torch.no_grad():
            outputs = self.model(**inputs)
        # OWLv2 pads images to a square; target size must be the padded square for correct boxes.
        side = max(h, w)
        results = self.processor.post_process_grounded_object_detection(
            outputs=outputs,
            threshold=min(threshold, self.threshold),
            target_sizes=torch.tensor([[side, side]]),
            text_labels=queries,
        )[0]
        detections = []
        for box, score, label in zip(
            results["boxes"], results["scores"], results["labels"], strict=False
        ):
            x1, y1, x2, y2 = [float(v) for v in box.tolist()]
            category = labels[int(label)]
            detections.append(
                Detection(
                    t_s=t_s,
                    frame_index=frame_index,
                    category=category,
                    box=geometry.box_from_pixels(x1, y1, x2, y2, w, h),
                    score=float(score),
                    frame_size=(h, w),
                )
            )
        return detections
