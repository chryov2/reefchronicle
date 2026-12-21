"""SAM 2.1 segmentation and chunked video mask propagation (transformers)."""

from __future__ import annotations

import logging
from collections.abc import Callable

import numpy as np

from reefchronicle_worker import geometry, hardware
from reefchronicle_worker.adapters._torch_common import (
    TorchAdapterBase,
    require_torch,
    to_pil,
    wrap_accelerator_errors,
)
from reefchronicle_worker.adapters.base import (
    AdapterInfo,
    Box,
    ProgressFn,
    Seed,
    Segment,
    Segmenter,
    Tracker,
    TrackFrame,
)
from reefchronicle_worker.video import frames_for_tracking

log = logging.getLogger("reefchronicle_worker.adapters.sam2")

MODEL_ID = "sam2.1-hiera-tiny"
MIN_MASK_AREA_FRAC = 0.0002
LOST_AFTER_FRAMES = 12


def _dtype(torch, device: str):
    return torch.bfloat16 if device == "cuda" else torch.float32


class Sam2Segmenter(TorchAdapterBase, Segmenter):
    id = "sam2"
    model_id = MODEL_ID

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None

    def info(self) -> AdapterInfo:
        spec = self.spec() if self.ready()[0] else None
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="SAM 2.1",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={"multimask_output": True},
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import Sam2Model, Sam2Processor

        path = self.snapshot()
        self.processor = Sam2Processor.from_pretrained(path, local_files_only=True)
        self.model = Sam2Model.from_pretrained(path, local_files_only=True)
        self.model.to(self.device).eval()
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        self.model = None
        self.processor = None
        super().unload()
        hardware.empty_cache(self.device)

    def segment(
        self, image: np.ndarray, box: Box | None = None, point: list[float] | None = None
    ) -> Segment:
        self.load()
        try:
            return self._segment(image, box, point)
        except Exception as exc:
            if wrap_accelerator_errors(exc) is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._segment(image, box, point)

    def _segment(self, image: np.ndarray, box: Box | None, point: list[float] | None) -> Segment:
        torch = self._torch
        assert self.model is not None and self.processor is not None
        h, w = image.shape[:2]
        kwargs = {}
        if box is not None:
            x1, y1, x2, y2 = geometry.box_to_pixels(box, w, h)
            kwargs["input_boxes"] = [[[float(x1), float(y1), float(x2), float(y2)]]]
        if point is not None:
            kwargs["input_points"] = [[[[float(point[0] * w), float(point[1] * h)]]]]
            kwargs["input_labels"] = [[[1]]]
        if not kwargs:
            raise ValueError("segment() needs a box or a point")
        inputs = self.processor(images=to_pil(image), return_tensors="pt", **kwargs).to(self.device)
        with torch.no_grad():
            outputs = self.model(**inputs, multimask_output=True)
        masks = self.processor.post_process_masks(
            outputs.pred_masks.float().cpu(), inputs["original_sizes"]
        )[0]
        scores = outputs.iou_scores.float().cpu().reshape(-1)
        masks = masks.reshape(-1, h, w)
        best = int(torch.argmax(scores).item())
        mask = masks[best].numpy().astype(np.uint8)
        return Segment(mask=mask, score=float(scores[best].item()), box=geometry.mask_bbox(mask))


class Sam2VideoTracker(TorchAdapterBase, Tracker):
    """Streams decoded frames through SAM 2's video predictor in bounded chunks.

    Every ``chunk_frames`` frames the inference session is discarded and re-seeded with the
    last confident mask, so memory does not grow with the length of the encounter.
    """

    id = "sam2-video"
    model_id = MODEL_ID

    def __init__(self, device: str | None = None) -> None:
        super().__init__(device)
        self.model = None
        self.processor = None

    def info(self) -> AdapterInfo:
        spec = self.spec() if self.ready()[0] else None
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="SAM 2.1 video",
            checkpoint=spec.repo_id if spec else self.model_id,
            version=(spec.snapshot_path().name if spec and spec.snapshot_path() else None),
            device=self.device,
            mock=False,
            params={
                "lost_after_frames": LOST_AFTER_FRAMES,
                "min_mask_area_frac": MIN_MASK_AREA_FRAC,
            },
            license=spec.license if spec else None,
        )

    def load(self) -> None:
        if self._loaded:
            return
        torch = require_torch()
        from transformers import Sam2VideoModel, Sam2VideoProcessor

        path = self.snapshot()
        self.processor = Sam2VideoProcessor.from_pretrained(path, local_files_only=True)
        self.model = Sam2VideoModel.from_pretrained(path, local_files_only=True)
        self.model.to(self.device).eval()
        self._torch = torch
        self._loaded = True

    def unload(self) -> None:
        self.model = None
        self.processor = None
        super().unload()
        hardware.empty_cache(self.device)

    def track(
        self,
        video_path: str,
        seed: Seed,
        start_s: float,
        end_s: float,
        *,
        max_side: int,
        chunk_frames: int,
        frame_step: int = 1,
        progress: ProgressFn | None = None,
        should_cancel: Callable[[], bool] | None = None,
        reverse: bool = False,
    ) -> list[TrackFrame]:
        self.load()
        args = (video_path, seed, start_s, end_s, max_side, chunk_frames, frame_step, reverse)
        try:
            return self._track(*args, progress, should_cancel)
        except Exception as exc:
            if wrap_accelerator_errors(exc) is exc or self.device == "cpu":
                raise
            self.fall_back_to_cpu(str(exc))
            return self._track(*args, progress, should_cancel)

    def _new_session(self):
        torch = self._torch
        return self.processor.init_video_session(
            inference_device=self.device,
            dtype=_dtype(torch, self.device),
            max_vision_features_cache_size=1,
        )

    def _prompt(self, session, inputs, h: int, w: int, seed_box: Box | None, seed_point, seed_mask):
        kwargs = {}
        if seed_mask is not None:
            kwargs["input_masks"] = seed_mask.astype(np.float32)
        elif seed_box is not None:
            x1, y1, x2, y2 = geometry.box_to_pixels(seed_box, w, h)
            kwargs["input_boxes"] = [[[float(x1), float(y1), float(x2), float(y2)]]]
        elif seed_point is not None:
            kwargs["input_points"] = [[[[float(seed_point[0] * w), float(seed_point[1] * h)]]]]
            kwargs["input_labels"] = [[[1]]]
        self.processor.add_inputs_to_inference_session(
            inference_session=session,
            frame_idx=0,
            obj_ids=1,
            original_size=inputs.original_sizes[0],
            **kwargs,
        )

    def _track(
        self,
        video_path: str,
        seed: Seed,
        start_s: float,
        end_s: float,
        max_side: int,
        chunk_frames: int,
        frame_step: int,
        reverse: bool,
        progress: ProgressFn | None,
        should_cancel: Callable[[], bool] | None,
    ) -> list[TrackFrame]:
        torch = self._torch
        assert self.model is not None and self.processor is not None
        frames_out: list[TrackFrame] = []
        session = None
        seed_box, seed_point, seed_mask = seed.box, seed.point, None
        if seed.rle is not None:
            seed_mask = geometry.rle_to_mask(seed.rle)
        in_chunk = 0
        lost = 0
        last_box: Box = seed.box or [0.4, 0.4, 0.2, 0.2]
        total = max(end_s - start_s, 1e-3)
        for n, frame in enumerate(
            frames_for_tracking(
                video_path,
                start_s,
                end_s,
                max_side=max_side,
                step=max(1, frame_step),
                reverse=reverse,
            )
        ):
            if should_cancel and should_cancel():
                break
            h, w = frame.image.shape[:2]
            inputs = self.processor(
                images=to_pil(frame.image), device=self.device, return_tensors="pt"
            )
            if session is None or in_chunk >= chunk_frames:
                if session is not None:
                    hardware.empty_cache(self.device)
                session = self._new_session()
                if seed_mask is not None and seed_mask.shape[:2] != (h, w):
                    import cv2

                    seed_mask = cv2.resize(seed_mask, (w, h), interpolation=cv2.INTER_NEAREST)
                self._prompt(session, inputs, h, w, seed_box, seed_point, seed_mask)
                in_chunk = 0
            with torch.no_grad():
                output = self.model(inference_session=session, frame=inputs.pixel_values[0])
            masks = self.processor.post_process_masks(
                [output.pred_masks], original_sizes=inputs.original_sizes, binarize=True
            )[0]
            mask = masks.reshape(-1, h, w)[0].cpu().numpy().astype(np.uint8)
            score = 1.0
            logits = getattr(output, "object_score_logits", None)
            if logits is not None:
                score = float(torch.sigmoid(logits.float()).reshape(-1)[0].item())
            area_frac = float(mask.sum()) / float(h * w)
            visible = area_frac >= MIN_MASK_AREA_FRAC and score >= 0.3
            in_chunk += 1
            if visible:
                lost = 0
                box = geometry.mask_bbox(mask) or last_box
                last_box = box
                # Next chunk re-seeds from the most recent confident mask.
                seed_mask, seed_box, seed_point = mask, None, None
                frames_out.append(
                    TrackFrame(
                        frame.t_s,
                        frame.frame_index,
                        box,
                        geometry.mask_to_polygon(mask),
                        geometry.mask_to_rle(mask),
                        score,
                        visible=True,
                    )
                )
            else:
                lost += 1
                frames_out.append(
                    TrackFrame(
                        frame.t_s, frame.frame_index, last_box, [], None, score, visible=False
                    )
                )
                if lost >= LOST_AFTER_FRAMES:
                    self.notes.append(f"lost object at {frame.t_s:.2f}s")
                    break
            if progress and n % 5 == 0:
                progress(
                    min(abs(frame.t_s - (end_s if reverse else start_s)) / total, 1.0),
                    f"propagating masks {frame.t_s:.1f}s",
                )
        hardware.empty_cache(self.device)
        return sorted(frames_out, key=lambda f: f.t_s)


class Sam2SmallVideoTracker(Sam2VideoTracker):
    """SAM 2.1 Hiera-S: a larger backbone than the default tiny one."""

    id = "sam2-video-small"
    model_id = "sam2.1-hiera-small"


class Sam2BasePlusVideoTracker(Sam2VideoTracker):
    """SAM 2.1 Hiera-B+: larger again."""

    id = "sam2-video-base-plus"
    model_id = "sam2.1-hiera-base-plus"
