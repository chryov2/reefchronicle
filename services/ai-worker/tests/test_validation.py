import csv
import json

import numpy as np
import pytest

from reefchronicle_worker import validation as v


def obs(oid, survey, date, entity, plot, emb, depth=10.0):
    return v.Observation(
        observation_id=oid,
        survey_id=survey,
        observed_at=date,
        true_entity_id=entity,
        plot_id=plot,
        depth_m=depth,
        embedding=np.asarray(emb, dtype=np.float32),
        ground_truth_source="test",
    )


def test_gallery_excludes_own_survey_and_future_surveys():
    a = obs("a1", "S1", "2027-01-01", "E1", "P1", [1, 0])
    b = obs("b2", "S2", "2027-02-01", "E1", "P1", [1, 0])
    c = obs("c2", "S2", "2027-02-01", "E2", "P1", [0, 1])
    d = obs("d3", "S3", "2027-03-01", "E2", "P1", [0, 1])
    data = [a, b, c, d]
    gallery = v.build_gallery(b, data, "earlier")
    assert [g.entity_id for g in gallery] == [
        "E1"
    ]  # only S1; same-survey c2 and future d3 excluded
    gallery = v.build_gallery(b, data, "other_surveys")
    assert sorted(g.entity_id for g in gallery) == ["E1", "E2"]  # d3 allowed, c2 still excluded
    assert all(len(g.embeddings) == 1 for g in gallery)


def test_outcomes_new_entities_and_metrics():
    data = [
        obs("a1", "S1", "2027-01-01", "E1", "P1", [1, 0, 0]),
        obs("a2", "S1", "2027-01-01", "E2", "P2", [0, 1, 0]),
        # S2: E1 seen again (appearance agrees), E3 is a new colony in P1.
        obs("b1", "S2", "2027-02-01", "E1", "P1", [0.95, 0.05, 0]),
        obs("b3", "S2", "2027-02-01", "E3", "P1", [0, 0, 1]),
    ]
    results = v.evaluate(data, threshold=60)
    by = {(r.observation_id, r.method): r for r in results}
    assert {r.observation_id for r in results} == {"b1", "b3"}  # S1 has no gallery
    # Appearance finds E1 for b1.
    assert by[("b1", "APPEARANCE_ONLY")].rank_of_true == 1
    assert by[("b1", "APPEARANCE_ONLY")].outcome == "TP"
    # b3's colony is new: location-only sees the same plot as E1 and makes a false match,
    # appearance-only correctly rejects it.
    assert by[("b3", "LOCATION_ONLY")].outcome == "FP"
    assert by[("b3", "APPEARANCE_ONLY")].outcome == "TN"
    m = v._metrics([r for r in results if r.method == "APPEARANCE_ONLY"])
    assert m["n_true_in_gallery"] == 1 and m["n_new_entities"] == 1
    assert m["top1_accuracy"] == 1.0 and m["false_matches"] == 0 and m["precision"] == 1.0


def test_mcnemar_and_paired_difference():
    assert v._mcnemar_exact(0, 0) is None
    assert v._mcnemar_exact(0, 6) == pytest.approx(2 * (1 / 64))
    assert v._mcnemar_exact(3, 3) == 1.0


def test_end_to_end_on_synthetic_data_writes_labelled_outputs(tmp_path):
    ds = v.synthetic_dataset(tmp_path / "ds" / "dataset.json", entities=10, surveys=4, seed=3)
    res = v.run(ds, tmp_path / "out", threshold=50, bootstrap_iterations=200)
    s = res["summary"]
    assert s["dataset"]["synthetic"] is True
    assert any("SYNTHETIC" in w for w in s["warnings"])
    assert set(s["methods"]) == {"APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED"}
    for m in s["methods"].values():
        assert 0 <= m["top1_accuracy"] <= m["top3_accuracy"] <= 1
        lo, hi = m["top1_ci"]
        assert lo is None or lo <= m["top1_accuracy"] <= hi
    # Synthetic plots hold several colonies, so location alone cannot single one out;
    # appearance (plus location) should do better. This checks the software, not the hypothesis.
    assert (
        s["methods"]["COMBINED"]["top1_accuracy"] >= s["methods"]["LOCATION_ONLY"]["top1_accuracy"]
    )
    with open(res["files"]["summary_csv"]) as f:
        rows = list(csv.DictReader(f))
    assert [r["method"] for r in rows] == ["APPEARANCE_ONLY", "LOCATION_ONLY", "COMBINED"]
    with open(res["files"]["report_html"]) as f:
        html = f.read()
    assert "SYNTHETIC" in html and "<svg" in html
    with open(res["files"]["summary_json"]) as f:
        assert json.load(f)["protocol"]["gallery"] == "earlier"


def test_csv_manifest_and_validation_errors(tmp_path):
    np.save(tmp_path / "e.npy", np.ones(4, dtype=np.float32))
    p = tmp_path / "d.csv"
    p.write_text(
        "observation_id,survey_id,observed_at,true_entity_id,plot_id,depth_m,embedding_path,taxon_genus,landmarks\n"
        "o1,S1,2027-01-01,E1,P1,8.5,e.npy,Acropora,pin-1;rock\n"
    )
    [o] = v.load_dataset(p)
    assert (
        o.embedding.shape == (4,)
        and o.taxon == {"genus": "Acropora"}
        and o.landmarks == ["pin-1", "rock"]
    )
    bad = tmp_path / "bad.csv"
    bad.write_text("observation_id,survey_id\no1,S1\n")
    with pytest.raises(ValueError, match="missing"):
        v.load_dataset(bad)


def test_validate_matching_job_through_the_worker_protocol(worker, tmp_path):
    ds = v.synthetic_dataset(tmp_path / "ds" / "dataset.json", entities=6, surveys=3, seed=5)
    ws = tmp_path / "ws"
    ws.mkdir()
    started = worker.call(
        "job.start",
        {
            "kind": "validate_matching",
            "job_id": "val-1",
            "workspace_dir": str(ws),
            "params": {"dataset_path": str(ds), "bootstrap": 50},
        },
    )
    assert started["result"]["status"] == "queued"
    done = worker.wait_terminal("val-1")
    assert done["event"] == "job.finished", done
    summary = done["data"]["result"]["summary"]
    assert summary["dataset"]["synthetic"] is True
    assert (ws / "validation" / "report.html").exists()
