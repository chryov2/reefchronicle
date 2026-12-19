"""Rule-based re-identification scorer.

Combines visual similarity (embedding cosine), shape similarity (contour descriptors),
taxonomy compatibility, plot compatibility, depth compatibility and landmark overlap into a
ranked candidate list with component scores. The weighting is explicit configuration, not a
learned model, so the three evaluation methods (appearance only, location only, combined)
are directly comparable in the scientific-validation module.

Scores are similarities in [0, 1]; the overall score is a 0-100 weighted mean over the
components that are available for the pair. They are **not** probabilities.
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any

import numpy as np

from reefchronicle_worker.adapters.base import (
    AdapterInfo,
    MatchCandidate,
    MatchQuery,
    MatchScore,
    ReIdentifier,
)
from reefchronicle_worker.geometry import shape_similarity

REID_VERSION = "rule-based-v1"

METHODS = ("APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED")

WEIGHTS: dict[str, dict[str, float]] = {
    "APPEARANCE_ONLY": {"visual": 0.7, "shape": 0.3},
    "LOCATION_ONLY": {"plot": 0.5, "depth": 0.3, "landmark": 0.2},
    "COMBINED": {
        "visual": 0.35,
        "shape": 0.15,
        "taxonomy": 0.15,
        "plot": 0.2,
        "depth": 0.1,
        "landmark": 0.05,
    },
}

DEPTH_TOLERANCE_M = 3.0


def cosine(a: np.ndarray, b: np.ndarray) -> float:
    na, nb = float(np.linalg.norm(a)), float(np.linalg.norm(b))
    if na == 0 or nb == 0:
        return 0.0
    return float(np.dot(a, b) / (na * nb))


def visual_similarity(query: np.ndarray | None, embeddings: list[np.ndarray]) -> float | None:
    if query is None or not embeddings:
        return None
    sims = [cosine(query, e) for e in embeddings if e is not None and e.size == query.size]
    if not sims:
        return None
    # Cosine in [-1, 1] → [0, 1]; take the best reference image.
    return round((max(sims) + 1.0) / 2.0, 4)


def taxonomy_compatibility(a: dict[str, Any] | None, b: dict[str, Any] | None) -> float | None:
    if not a or not b:
        return None
    for rank, score in (("species", 1.0), ("genus", 0.9), ("family", 0.7), ("order", 0.5)):
        va, vb = a.get(rank), b.get(rank)
        if va and vb:
            if va.lower() == vb.lower():
                return score
            # Both known at this rank and different: incompatibility grows with specificity.
            if rank == "species":
                continue  # species mismatch is weak evidence; check genus next
            return 0.1 if rank == "genus" else 0.05
    return 0.5  # nothing comparable at any rank


def plot_compatibility(a: str | None, b: str | None) -> float | None:
    if a is None or b is None:
        return None
    return 1.0 if a == b else 0.0


def depth_compatibility(
    a: float | None, b: float | None, tol: float = DEPTH_TOLERANCE_M
) -> float | None:
    if a is None or b is None:
        return None
    diff = abs(float(a) - float(b))
    return round(float(max(0.0, 1.0 - diff / (2 * tol))), 4)


def landmark_overlap(a: Sequence[str], b: Sequence[str]) -> float | None:
    sa, sb = {x.lower() for x in a}, {x.lower() for x in b}
    if not sa or not sb:
        return None
    return round(len(sa & sb) / len(sa | sb), 4)


class RuleBasedReIdentifier(ReIdentifier):
    id = "rule-based"

    def __init__(self, weights: dict[str, dict[str, float]] | None = None) -> None:
        self.weights = weights or WEIGHTS

    def info(self) -> AdapterInfo:
        return AdapterInfo(
            role=self.role,
            id=self.id,
            family="rule-based-reidentifier",
            checkpoint=None,
            version=REID_VERSION,
            device="cpu",
            mock=False,
            params={"weights": self.weights, "depth_tolerance_m": DEPTH_TOLERANCE_M},
        )

    def components(self, query: MatchQuery, cand: MatchCandidate) -> dict[str, float | None]:
        return {
            "visual": visual_similarity(query.embedding, cand.embeddings),
            "shape": shape_similarity(query.shape, cand.shape),
            "taxonomy": taxonomy_compatibility(query.taxon, cand.taxon),
            "plot": plot_compatibility(query.plot_id, cand.plot_id),
            "depth": depth_compatibility(query.depth_m, cand.depth_m),
            "landmark": landmark_overlap(query.landmarks, cand.landmarks),
        }

    def overall(self, components: dict[str, float | None], method: str) -> int:
        weights = self.weights[method]
        num = 0.0
        den = 0.0
        for key, w in weights.items():
            value = components.get(key)
            if value is None:
                continue
            num += w * value
            den += w
        if den == 0:
            return 0
        return round(100 * num / den)

    def rank(
        self, query: MatchQuery, candidates: Sequence[MatchCandidate], method: str = "COMBINED"
    ) -> list[MatchScore]:
        if method not in self.weights:
            raise ValueError(f"unknown method {method!r}; expected one of {METHODS}")
        scored = []
        for cand in candidates:
            comps = self.components(query, cand)
            # Components outside the method are reported but not weighted.
            scored.append((self.overall(comps, method), comps, cand))
        scored.sort(key=lambda s: (-s[0], s[2].entity_id))
        return [
            MatchScore(
                entity_id=cand.entity_id,
                code=cand.code,
                rank=i + 1,
                overall_score=score,
                components=comps,
            )
            for i, (score, comps, cand) in enumerate(scored)
        ]
