"""Adapter interfaces.

Domain logic (jobs) depends only on these abstract classes. Concrete adapters wrap a specific
model family (or a deterministic mock) and must never leak model-specific types across this
boundary. Every adapter reports provenance through :meth:`Adapter.info`.
"""

from __future__ import annotations

from abc import ABC, abstractmethod
from collections.abc import Callable, Iterable, Sequence
from dataclasses import asdict, dataclass, field
from typing import Any

import numpy as np

Box = list[float]
Polygon = list[list[float]]
ProgressFn = Callable[[float, str], None]


class AdapterUnavailable(Exception):
    """The adapter cannot run: missing dependency or missing weights."""

    def __init__(self, message: str, model_id: str | None = None) -> None:
        super().__init__(message)
        self.model_id = model_id


class AcceleratorError(Exception):
    """A device-level failure (OOM, driver) that may succeed on CPU."""


@dataclass(frozen=True)
class AdapterInfo:
    role: str
    id: str
    family: str
    checkpoint: str | None
    version: str | None
    device: str
    mock: bool
    params: dict[str, Any] = field(default_factory=dict)
    license: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class Detection:
    t_s: float
    frame_index: int
    category: str
    box: Box
    score: float
    frame_size: tuple[int, int]  # (height, width) of the analysed frame

    def to_dict(self) -> dict[str, Any]:
        return {
            "t_s": self.t_s,
            "frame_index": self.frame_index,
            "category": self.category,
            "box": [round(v, 5) for v in self.box],
            "score": round(float(self.score), 4),
            "frame_size": list(self.frame_size),
        }


@dataclass
class Segment:
    """A mask for one object in one frame."""

    mask: np.ndarray  # uint8 (h, w)
    score: float
    box: Box | None = None


@dataclass
class TrackFrame:
    t_s: float
    frame_index: int
    box: Box
    polygon: Polygon
    rle: dict[str, Any] | None
    score: float
    visible: bool = True

    def to_dict(self) -> dict[str, Any]:
        return {
            "t_s": self.t_s,
            "frame_index": self.frame_index,
            "bbox": [round(v, 5) for v in self.box],
            "polygon": self.polygon,
            "rle": self.rle,
            "score": round(float(self.score), 4),
            "visible": self.visible,
        }


@dataclass
class Seed:
    """Where tracking starts: a time plus a box, a point or a mask."""

    t_s: float
    box: Box | None = None
    point: list[float] | None = None
    rle: dict[str, Any] | None = None
    category: str = "object"
    score: float = 1.0


@dataclass
class Track:
    track_id: str
    category: str
    origin: str  # AUTO | MANUAL | CORRECTED
    frames: list[TrackFrame]
    confidence: float
    tracking_quality: str  # GOOD | UNCERTAIN | LOST
    frame_size: tuple[int, int]
    notes: list[str] = field(default_factory=list)

    @property
    def start_s(self) -> float:
        return self.frames[0].t_s if self.frames else 0.0

    @property
    def end_s(self) -> float:
        return self.frames[-1].t_s if self.frames else 0.0

    def visible_frames(self) -> list[TrackFrame]:
        return [f for f in self.frames if f.visible]


@dataclass
class Identification:
    ranks: dict[str, dict[str, Any]]
    display_name: str
    display_rank: str | None
    alternatives: list[dict[str, Any]]
    frames_used: list[float]
    calibrated: bool = False
    extra: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        out = {
            "ranks": self.ranks,
            "display_name": self.display_name,
            "display_rank": self.display_rank,
            "alternatives": self.alternatives,
            "frames_used": self.frames_used,
            "calibrated": self.calibrated,
        }
        out.update(self.extra)
        return out


@dataclass
class ConditionAssessment:
    """Per-flag condition suggestions for one coral track, e.g. ``possible_bleaching``.

    Each flag is ``{"score": 0..1, "flag": bool, "threshold": float}``. Scores are not
    calibrated probabilities; the flag only means the score passed the adapter's threshold.
    """

    flags: dict[str, dict[str, Any]]
    frames_used: list[float] = field(default_factory=list)
    calibrated: bool = False
    extra: dict[str, Any] = field(default_factory=dict)

    def to_dict(self) -> dict[str, Any]:
        out = {
            "flags": self.flags,
            "frames_used": self.frames_used,
            "calibrated": self.calibrated,
        }
        out.update(self.extra)
        return out


@dataclass
class MatchQuery:
    embedding: np.ndarray | None
    shape: dict[str, Any] | None
    taxon: dict[str, Any] | None  # {"genus":..., "family":..., "scientific_name":...}
    plot_id: str | None
    depth_m: float | None
    landmarks: list[str]


@dataclass
class MatchCandidate:
    entity_id: str
    embeddings: list[np.ndarray]
    shape: dict[str, Any] | None
    taxon: dict[str, Any] | None
    plot_id: str | None
    depth_m: float | None
    landmarks: list[str]
    code: str | None = None


@dataclass
class MatchScore:
    entity_id: str
    rank: int
    overall_score: int  # 0-100
    components: dict[str, float | None]
    code: str | None = None

    def to_dict(self) -> dict[str, Any]:
        return {
            "entity_id": self.entity_id,
            "code": self.code,
            "rank": self.rank,
            "overall_score": self.overall_score,
            "components": self.components,
        }


class Adapter(ABC):
    role: str = "adapter"
    id: str = "base"

    @abstractmethod
    def info(self) -> AdapterInfo: ...

    def ready(self) -> tuple[bool, str | None]:
        """Whether the adapter can run now, and why not if it cannot."""
        return True, None

    def load(self) -> None:  # noqa: B027 - optional hook
        """Load weights. Idempotent. Raises AdapterUnavailable."""

    def unload(self) -> None:  # noqa: B027 - optional hook
        """Release memory."""


class Detector(Adapter):
    role = "detector"

    @abstractmethod
    def detect(
        self,
        image: np.ndarray,
        categories: Sequence[str],
        t_s: float,
        frame_index: int,
        threshold: float = 0.25,
    ) -> list[Detection]: ...


class Segmenter(Adapter):
    role = "segmenter"

    @abstractmethod
    def segment(
        self,
        image: np.ndarray,
        box: Box | None = None,
        point: list[float] | None = None,
    ) -> Segment: ...


class Tracker(Adapter):
    role = "tracker"

    @abstractmethod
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
        """Follow the seeded object through [start_s, end_s], frames in time order.

        The seed belongs to the first processed frame: ``start_s``, or ``end_s`` when
        ``reverse`` (tracking backward in time from the seed).
        ``frame_step`` processes every n-th decoded frame (the UI interpolates between
        keyframes); ``chunk_frames`` bounds memory per propagation chunk.
        """


class TaxonomyClassifier(Adapter):
    role = "taxonomy_classifier"

    @abstractmethod
    def classify(
        self, crops: Iterable[np.ndarray], category: str | None = None
    ) -> Identification: ...


class ConditionAssessor(Adapter):
    role = "condition_assessor"

    @abstractmethod
    def applies_to(self, category: str | None) -> bool:
        """Whether the adapter can judge tracks of this detection category."""

    @abstractmethod
    def assess(
        self, crops: Iterable[np.ndarray], category: str | None = None
    ) -> ConditionAssessment:
        """Suggest condition flags from the track's representative crops."""


class EmbeddingExtractor(Adapter):
    role = "embedding_extractor"

    @abstractmethod
    def embed(self, crops: Iterable[np.ndarray]) -> np.ndarray:
        """Return one L2-normalized embedding (D,) summarizing the crops."""


class ReIdentifier(Adapter):
    role = "reidentifier"

    @abstractmethod
    def rank(
        self, query: MatchQuery, candidates: Sequence[MatchCandidate], method: str = "COMBINED"
    ) -> list[MatchScore]: ...
