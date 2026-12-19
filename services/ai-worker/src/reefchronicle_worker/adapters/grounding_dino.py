"""Grounding DINO open-vocabulary detector (Hugging Face transformers)."""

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


class GroundingDinoDetector(TorchAdapterBase, Detector):
    id = "grounding-dino"
    model_id = "grounding-dino-tiny"

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None
        self.box_threshold = 0.3
        self.text_threshold = 0.25

    def info(self) -> AdapterInfo:
        spec = self.spec() if self.ready()[0] else None
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="Grounding DINO",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"box_threshold": self.box_threshold, "text_threshold": self.text_threshold},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import (
            AutoProcessor,
            GroundingDinoForObjectDetection,
        )

        path = self.snapshot()
        self.processor = AutoProcessor.from_pretrained(path, local_files_only=True)
        self.model = GroundingDinoForObjectDetection.from_pretrained(path, local_files_only=True)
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
        # Grounding DINO expects lower-case phrases separated by periods.
        text = ". ".join(labels) + "."
        pil = to_pil(image)
        inputs = self.processor(images=pil, text=text, return_tensors="pt").to(self.device)
        with torch.no_grad():
            outputs = self.model(**inputs)
        results = self.processor.post_process_grounded_object_detection(
            outputs,
            inputs["input_ids"],
            threshold=max(threshold, self.box_threshold),
            text_threshold=self.text_threshold,
            target_sizes=[(h, w)],
        )[0]
        detections = []
        text_labels = results.get("text_labels") or results.get("labels") or []
        for box, score, label in zip(
            results["boxes"], results["scores"], text_labels, strict=False
        ):
            x1, y1, x2, y2 = [float(v) for v in box.tolist()]
            category = _snap_label(str(label), labels)
            if category is None:
                continue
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


def _snap_label(raw: str, labels: Sequence[str]) -> str | None:
    """Map a grounded phrase (which may merge tokens) back onto a requested category."""
    raw = raw.strip().lower()
    if not raw:
        return None
    if raw in labels:
        return raw
    # Prefer the longest requested label contained in the phrase, then any overlap.
    containing = [lab for lab in labels if lab in raw or raw in lab]
    if containing:
        return max(containing, key=len)
    words = set(raw.split())
    overlapping = [lab for lab in labels if words & set(lab.split())]
    return overlapping[0] if overlapping else None
