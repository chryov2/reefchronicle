import numpy as np
import pytest

from reefchronicle_worker.adapters.base import MatchCandidate, MatchQuery
from reefchronicle_worker.adapters.reid import (
    METHODS,
    RuleBasedReIdentifier,
    depth_compatibility,
    landmark_overlap,
    taxonomy_compatibility,
)
from reefchronicle_worker.geometry import ellipse_mask, shape_descriptor


def unit(v):
    v = np.asarray(v, dtype=np.float32)
    return v / np.linalg.norm(v)


@pytest.fixture
def scenario():
    """Query looks like COR-0027 visually but sits in the same plot as COR-0031."""
    round_shape = shape_descriptor(ellipse_mask([0.2, 0.2, 0.6, 0.6], 120, 120))
    tall = np.zeros((120, 120), np.uint8)
    tall[10:110, 50:70] = 1
    tall_shape = shape_descriptor(tall)
    query = MatchQuery(
        embedding=unit([1.0, 0.0, 0.0, 0.1]),
        shape=round_shape,
        taxon={"genus": "Acropora", "family": "Acroporidae"},
        plot_id="P03",
        depth_m=12.0,
        landmarks=["mooring block", "big porites"],
    )
    candidates = [
        MatchCandidate(  # visually identical, but recorded in another plot and deeper
            "cor-27",
            [unit([1.0, 0.0, 0.0, 0.1])],
            round_shape,
            {"genus": "Acropora", "family": "Acroporidae"},
            "P07",
            20.0,
            ["sand channel"],
            code="COR-0027",
        ),
        MatchCandidate(  # same plot/depth/landmarks, different look and different genus
            "cor-31",
            [unit([0.0, 1.0, 0.0, 0.0])],
            tall_shape,
            {"genus": "Porites", "family": "Poritidae"},
            "P03",
            12.5,
            ["mooring block"],
            code="COR-0031",
        ),
        MatchCandidate(  # moderately similar in every respect
            "cor-40",
            [unit([0.7, 0.7, 0.0, 0.0])],
            round_shape,
            {"genus": "Acropora", "family": "Acroporidae"},
            "P03",
            14.0,
            ["big porites"],
            code="COR-0040",
        ),
    ]
    return query, candidates


def test_methods_rank_differently(scenario):
    query, candidates = scenario
    reid = RuleBasedReIdentifier()
    by_method = {m: reid.rank(query, candidates, m) for m in METHODS}
    assert by_method["APPEARANCE_ONLY"][0].entity_id == "cor-27"
    assert by_method["LOCATION_ONLY"][0].entity_id in {"cor-31", "cor-40"}
    assert by_method["LOCATION_ONLY"][-1].entity_id == "cor-27"
    combined = by_method["COMBINED"]
    assert combined[0].entity_id == "cor-40"  # agrees on both axes
    assert [m.rank for m in combined] == [1, 2, 3]
    assert all(0 <= m.overall_score <= 100 for m in combined)
    top = combined[0].to_dict()
    assert set(top["components"]) == {"visual", "shape", "taxonomy", "plot", "depth", "landmark"}
    assert top["code"] == "COR-0040"


def test_missing_components_are_none_and_skipped(scenario):
    query, candidates = scenario
    query.embedding = None
    query.shape = None
    reid = RuleBasedReIdentifier()
    ranked = reid.rank(query, candidates, "APPEARANCE_ONLY")
    assert all(m.components["visual"] is None and m.components["shape"] is None for m in ranked)
    assert all(m.overall_score == 0 for m in ranked)
    ranked = reid.rank(query, candidates, "COMBINED")
    assert ranked[0].overall_score > 0


def test_component_functions():
    assert taxonomy_compatibility({"genus": "Acropora"}, {"genus": "Acropora"}) == 0.9
    assert (
        taxonomy_compatibility(
            {"genus": "Acropora", "family": "Acroporidae"},
            {"genus": "Porites", "family": "Poritidae"},
        )
        == 0.1
    )
    assert (
        taxonomy_compatibility(
            {"species": "Acropora millepora", "genus": "Acropora"},
            {"species": "Acropora tenuis", "genus": "Acropora"},
        )
        == 0.9
    )
    assert taxonomy_compatibility(None, {"genus": "x"}) is None
    assert depth_compatibility(10, 10) == 1.0
    assert depth_compatibility(10, 16) == 0.0
    assert depth_compatibility(None, 3) is None
    assert landmark_overlap(["A", "b"], ["a"]) == 0.5
    assert landmark_overlap([], ["a"]) is None


def test_unknown_method_rejected(scenario):
    query, candidates = scenario
    with pytest.raises(ValueError):
        RuleBasedReIdentifier().rank(query, candidates, "MAGIC")
