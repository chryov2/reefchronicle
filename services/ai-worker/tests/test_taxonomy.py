from reefchronicle_worker.taxonomy import (
    RANKS,
    aggregate_ranks,
    display_name,
    load_taxa,
    normalize_category,
    softmax,
)


def test_taxon_list_loads_with_hierarchy_and_sources():
    taxa = load_taxa()
    assert len(taxa.taxa) >= 120
    for t in taxa.taxa:
        assert t.lineage["kingdom"] and t.lineage["genus"] and t.lineage["species"]
        assert t.source.get("provider") == "WoRMS"
    turtle = taxa.find("Chelonia mydas")
    assert turtle is not None
    assert turtle.aphia_id == 137206
    assert turtle.common_name == "Green sea turtle"
    assert turtle.category == "turtle"


def test_by_category_falls_back_to_all():
    taxa = load_taxa()
    assert all(t.category == "shark" for t in taxa.by_category("sharks"))
    assert len(taxa.by_category("hard coral")) > 10
    assert taxa.by_category("spaceship") == taxa.taxa
    assert normalize_category("Sea Turtle") == "turtle"


def test_aggregate_prefers_genus_when_species_is_weak():
    taxa = load_taxa().by_category("coral")
    acropora = [t for t in taxa if t.lineage["genus"] == "Acropora"]
    assert len(acropora) >= 3
    others = [t for t in taxa if t.lineage["genus"] != "Acropora"][:5]
    # Probability spread evenly across Acropora species: genus strong, species weak.
    candidates = [(t, 0.9 / len(acropora)) for t in acropora] + [
        (t, 0.1 / len(others)) for t in others
    ]
    result = aggregate_ranks(candidates)
    assert result["ranks"]["genus"]["name"] == "Acropora"
    assert result["display_rank"] == "genus"
    assert result["display_name"] == "Acropora sp."
    assert result["calibrated"] is False
    assert result["alternatives"][0]["scientific_name"].startswith("Acropora")


def test_aggregate_shows_species_when_confident_and_handles_missing_class():
    taxa = load_taxa()
    turtle = taxa.find("Chelonia mydas")
    hawksbill = taxa.find("Eretmochelys imbricata")
    assert turtle is not None and hawksbill is not None
    assert turtle.lineage["class"] is None  # WoRMS gives no class rank for sea turtles
    result = aggregate_ranks([(turtle, 0.85), (hawksbill, 0.15)])
    assert result["display_rank"] == "species"
    assert result["display_name"] == "Chelonia mydas"
    assert result["common_name"] == "Green sea turtle"
    assert result["aphia_id"] == 137206


def test_aggregate_unidentified_when_nothing_is_confident():
    taxa = load_taxa().taxa[:50]
    result = aggregate_ranks([(t, 1 / 50) for t in taxa])
    # Kingdom is always Animalia/Plantae/Chromista... whichever dominates may pass, but
    # nothing below a coarse rank should be displayed with confidence.
    assert result["display_rank"] in (None, "kingdom", "phylum")
    assert display_name({}, None) == "Unidentified"


def test_softmax_and_rank_order():
    p = softmax([1.0, 2.0, 3.0])
    assert abs(sum(p) - 1.0) < 1e-9 and p[2] > p[1] > p[0]
    assert RANKS[-1] == "species"
