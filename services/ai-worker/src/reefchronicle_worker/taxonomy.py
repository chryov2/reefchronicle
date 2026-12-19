"""Taxon candidate list and hierarchical confidence aggregation.

Classifiers score *leaf candidates* (usually species). This module turns those scores into
per-rank confidences (genus confidence = sum of its species' probabilities, etc.) and picks
the most specific rank that meets the display threshold, so a weak species guess is shown
as "Acropora sp." instead of a confident-looking binomial.

Confidences are model similarity scores normalized with a softmax; they are **not**
calibrated probabilities and every output says so (``calibrated: false``).
"""

from __future__ import annotations

import json
from dataclasses import dataclass, field
from functools import lru_cache
from importlib import resources
from typing import Any

RANKS = ["kingdom", "phylum", "class", "order", "family", "genus", "species"]
DEFAULT_DISPLAY_THRESHOLD = 0.6
DEFAULT_SPECIES_THRESHOLD = 0.7


@dataclass(frozen=True)
class Taxon:
    scientific_name: str
    rank: str
    category: str
    common_names: tuple[str, ...]
    aphia_id: int | None
    lineage: dict[str, str | None]
    source: dict[str, Any] = field(default_factory=dict)

    @property
    def common_name(self) -> str | None:
        return self.common_names[0] if self.common_names else None

    def name_at(self, rank: str) -> str | None:
        return self.lineage.get(rank)

    def prompt_text(self) -> str:
        """Natural-language label used by zero-shot classifiers."""
        if self.common_name:
            return f"a photo of {self.common_name} ({self.scientific_name})"
        return f"a photo of {self.scientific_name}"


@dataclass(frozen=True)
class TaxonList:
    taxa: tuple[Taxon, ...]
    version: int
    retrieved_at: str | None

    def by_category(self, category: str | None) -> tuple[Taxon, ...]:
        if not category:
            return self.taxa
        wanted = normalize_category(category)
        subset = tuple(t for t in self.taxa if t.category == wanted)
        return subset or self.taxa

    def find(self, scientific_name: str) -> Taxon | None:
        for t in self.taxa:
            if t.scientific_name.lower() == scientific_name.lower():
                return t
        return None


CATEGORY_ALIASES = {
    "sea turtle": "turtle",
    "turtles": "turtle",
    "sharks": "shark",
    "rays": "ray",
    "manta ray": "ray",
    "stingray": "ray",
    "fishes": "fish",
    "reef fish": "fish",
    "octopuses": "octopus",
    "cuttlefish": "octopus",
    "squid": "octopus",
    "jellyfishes": "jellyfish",
    "crustaceans": "crustacean",
    "crab": "crustacean",
    "shrimp": "crustacean",
    "lobster": "crustacean",
    "nudibranchs": "nudibranch",
    "sea slug": "nudibranch",
    "hard coral": "coral",
    "branching coral": "coral",
    "massive coral": "coral",
    "plate coral": "coral",
    "table coral": "coral",
    "stony coral": "coral",
    "corals": "coral",
    "soft corals": "soft coral",
    "sea fans": "sea fan",
    "gorgonian": "sea fan",
    "sea anemone": "anemone",
    "anemones": "anemone",
    "seaweed": "algae",
    "seagrass": "algae",
}


def normalize_category(category: str) -> str:
    c = category.strip().lower()
    return CATEGORY_ALIASES.get(c, c)


@lru_cache(maxsize=1)
def load_taxa() -> TaxonList:
    data = json.loads(
        resources.files("reefchronicle_worker").joinpath("data/marine_taxa.json").read_text("utf-8")
    )
    taxa = []
    for raw in data["taxa"]:
        lineage = {r: raw.get(r) for r in RANKS}
        if raw.get("rank") == "species" and not lineage.get("species"):
            lineage["species"] = raw["scientific_name"]
        taxa.append(
            Taxon(
                scientific_name=raw["scientific_name"],
                rank=raw.get("rank", "species"),
                category=normalize_category(raw.get("category", "")),
                common_names=tuple(c["name"] for c in raw.get("common_names", [])),
                aphia_id=raw.get("aphia_id"),
                lineage=lineage,
                source=raw.get("source", {}),
            )
        )
    return TaxonList(tuple(taxa), data.get("version", 1), data.get("retrieved_at"))


def softmax(scores: list[float], temperature: float = 1.0) -> list[float]:
    import math

    if not scores:
        return []
    scaled = [s / temperature for s in scores]
    m = max(scaled)
    exps = [math.exp(s - m) for s in scaled]
    total = sum(exps) or 1.0
    return [e / total for e in exps]


def aggregate_ranks(
    candidates: list[tuple[Taxon, float]],
    display_threshold: float = DEFAULT_DISPLAY_THRESHOLD,
    species_threshold: float = DEFAULT_SPECIES_THRESHOLD,
    top_k: int = 5,
) -> dict[str, Any]:
    """Build the identification payload from (taxon, probability) pairs.

    Per rank, the winning name is the one with the highest summed probability. The display
    rank is the most specific rank whose confidence reaches the threshold (species needs
    the stricter ``species_threshold``).
    """
    ranks: dict[str, dict[str, Any]] = {}
    for rank in RANKS:
        totals: dict[str, float] = {}
        for taxon, p in candidates:
            name = taxon.name_at(rank)
            if name:
                totals[name] = totals.get(name, 0.0) + p
        if totals:
            best = max(totals.items(), key=lambda kv: kv[1])
            ranks[rank] = {"name": best[0], "confidence": round(best[1], 4)}

    display_rank = None
    for rank in RANKS:
        entry = ranks.get(rank)
        if not entry:
            # Some lineages lack a rank in the source classification (e.g. no class for
            # sea turtles in WoRMS); skip it rather than stopping the descent.
            continue
        threshold = species_threshold if rank == "species" else display_threshold
        if entry["confidence"] >= threshold:
            display_rank = rank
        else:
            break

    sorted_candidates = sorted(candidates, key=lambda c: c[1], reverse=True)
    alternatives = [
        {
            "scientific_name": t.scientific_name,
            "common_name": t.common_name,
            "rank": t.rank,
            "aphia_id": t.aphia_id,
            "confidence": round(p, 4),
        }
        for t, p in sorted_candidates[:top_k]
    ]
    top_taxon = sorted_candidates[0][0] if sorted_candidates else None
    return {
        "ranks": ranks,
        "display_name": display_name(ranks, display_rank),
        "display_rank": display_rank,
        "top_candidate": alternatives[0] if alternatives else None,
        "alternatives": alternatives,
        "common_name": top_taxon.common_name if top_taxon and display_rank == "species" else None,
        "aphia_id": top_taxon.aphia_id if top_taxon and display_rank == "species" else None,
        "thresholds": {"display": display_threshold, "species": species_threshold},
        "calibrated": False,
    }


def display_name(ranks: dict[str, dict[str, Any]], display_rank: str | None) -> str:
    if display_rank is None:
        return "Unidentified"
    name = ranks[display_rank]["name"]
    if display_rank == "species":
        return name
    if display_rank == "genus":
        return f"{name} sp."
    return f"{name} ({display_rank})"
