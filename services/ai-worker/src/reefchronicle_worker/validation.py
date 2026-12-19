# ruff: noqa: E501, RUF001, RUF002  (HTML/SVG report templates and typographic dashes in output)
"""Scientific validation of long-term coral re-identification.

Research question: does combining local reef position and visual appearance improve long-term
coral re-identification compared with visual appearance alone?

Methods compared (same scorer, different evidence; see ``adapters/reid.py``):

- **A** ``APPEARANCE_ONLY``: visual embedding + shape.
- **B** ``LOCATION_ONLY``: monitoring plot + depth + landmarks.
- **C** ``COMBINED``: all of the above plus taxonomy compatibility.

Protocol (designed to avoid the common leakage mistakes):

1. Ground truth comes from the dataset's ``true_entity_id`` column, which must be established
   independently of the methods being tested (e.g. physical tags, expert matching, field notes).
   The column ``ground_truth_source`` documents how.
2. Splits are **by survey**, never by frame. Each query observation is matched against a gallery
   built only from *other* surveys, by default only *earlier* ones (the real longitudinal use
   case). Observations from the query's own survey/dive are never in its gallery.
3. A query whose true entity is absent from the gallery is a "new colony" case: the correct
   output is *no match*. Returning any entity above the decision threshold is a false match.
4. Uncertainty is reported with a cluster bootstrap that resamples whole surveys.

Nothing here fabricates results: every number is computed from the dataset you supply, and the
report states the sample size and warns when it is too small to support conclusions.
"""

from __future__ import annotations

import csv
import html
import json
import math
import random
import statistics
import time
from collections import defaultdict
from collections.abc import Sequence
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

import numpy as np

from reefchronicle_worker.adapters.base import MatchCandidate, MatchQuery
from reefchronicle_worker.adapters.reid import METHODS, RuleBasedReIdentifier

METHOD_LABELS = {
    "APPEARANCE_ONLY": "A · appearance only",
    "LOCATION_ONLY": "B · location only",
    "COMBINED": "C · combined",
}
DEFAULT_THRESHOLD = 50
MIN_QUERIES_FOR_CONCLUSIONS = 30


@dataclass
class Observation:
    observation_id: str
    survey_id: str
    observed_at: str
    true_entity_id: str
    plot_id: str | None = None
    depth_m: float | None = None
    embedding: np.ndarray | None = None
    shape: dict[str, Any] | None = None
    taxon: dict[str, Any] | None = None
    landmarks: list[str] = field(default_factory=list)
    review_time_s: float | None = None
    ground_truth_source: str | None = None
    synthetic: bool = False


# ── Loading ──────────────────────────────────────────────────────────────────


def _float(v: Any) -> float | None:
    if v is None or v == "":
        return None
    try:
        f = float(v)
    except (TypeError, ValueError):
        return None
    return f if math.isfinite(f) else None


def _load_embedding(value: Any, base: Path) -> np.ndarray | None:
    if value is None or value == "":
        return None
    if isinstance(value, list):
        return np.asarray(value, dtype=np.float32)
    p = Path(str(value))
    if not p.is_absolute():
        p = base / p
    if not p.exists():
        return None
    return np.load(p).astype(np.float32).reshape(-1)


def _json_or_none(value: Any) -> Any:
    if value is None or value == "":
        return None
    if isinstance(value, dict | list):
        return value
    try:
        return json.loads(value)
    except (TypeError, json.JSONDecodeError):
        return None


def load_dataset(path: str | Path) -> list[Observation]:
    """Loads a dataset manifest (`.json` list of objects, or `.csv` with the same columns).

    Required columns: observation_id, survey_id, observed_at, true_entity_id.
    Optional: plot_id, depth_m, embedding_path (or embedding list), shape (JSON),
    taxon (JSON) or taxon_genus/taxon_family, landmarks (JSON list or ';'-separated),
    review_time_s, ground_truth_source, synthetic.
    """
    path = Path(path)
    base = path.parent
    if path.suffix.lower() == ".json":
        rows = json.loads(path.read_text())
        if isinstance(rows, dict):
            rows = rows.get("observations", [])
    else:
        with path.open(newline="") as f:
            rows = list(csv.DictReader(f))
    out: list[Observation] = []
    for i, r in enumerate(rows):
        missing = [
            k
            for k in ("observation_id", "survey_id", "observed_at", "true_entity_id")
            if not r.get(k)
        ]
        if missing:
            raise ValueError(f"row {i + 1}: missing {', '.join(missing)}")
        taxon = _json_or_none(r.get("taxon"))
        if taxon is None and (r.get("taxon_genus") or r.get("taxon_family")):
            taxon = {
                k: v
                for k, v in {"genus": r.get("taxon_genus"), "family": r.get("taxon_family")}.items()
                if v
            }
        landmarks_raw = r.get("landmarks")
        landmarks = _json_or_none(landmarks_raw)
        if not isinstance(landmarks, list):
            landmarks = [s.strip() for s in str(landmarks_raw or "").split(";") if s.strip()]
        out.append(
            Observation(
                observation_id=str(r["observation_id"]),
                survey_id=str(r["survey_id"]),
                observed_at=str(r["observed_at"]),
                true_entity_id=str(r["true_entity_id"]),
                plot_id=r.get("plot_id") or None,
                depth_m=_float(r.get("depth_m")),
                embedding=_load_embedding(r.get("embedding") or r.get("embedding_path"), base),
                shape=_json_or_none(r.get("shape")),
                taxon=taxon,
                landmarks=[str(x) for x in landmarks],
                review_time_s=_float(r.get("review_time_s")),
                ground_truth_source=r.get("ground_truth_source") or None,
                synthetic=str(r.get("synthetic", "")).lower() in ("1", "true", "yes"),
            )
        )
    return out


# ── Evaluation ───────────────────────────────────────────────────────────────


@dataclass
class QueryResult:
    observation_id: str
    survey_id: str
    method: str
    true_entity_id: str
    true_in_gallery: bool
    gallery_size: int
    top1_entity_id: str | None
    top1_score: int | None
    rank_of_true: int | None
    decision: str  # matched entity id or "NEW"
    outcome: str  # TP | FP | FN | TN
    time_ms: float
    components_top1: dict[str, float | None]


def build_gallery(
    query: Observation, observations: Sequence[Observation], mode: str
) -> list[MatchCandidate]:
    """Entities represented only by observations from other surveys (earlier ones by default)."""
    by_entity: dict[str, list[Observation]] = defaultdict(list)
    for o in observations:
        if o.survey_id == query.survey_id or o.observation_id == query.observation_id:
            continue
        if mode == "earlier" and not (o.observed_at < query.observed_at):
            continue
        by_entity[o.true_entity_id].append(o)
    gallery = []
    for entity_id, obs in by_entity.items():
        latest = max(obs, key=lambda o: o.observed_at)
        depths = [o.depth_m for o in obs if o.depth_m is not None]
        gallery.append(
            MatchCandidate(
                entity_id=entity_id,
                embeddings=[o.embedding for o in obs if o.embedding is not None],
                shape=latest.shape,
                taxon=latest.taxon,
                plot_id=latest.plot_id,
                depth_m=statistics.median(depths) if depths else None,
                landmarks=sorted({lm for o in obs for lm in o.landmarks}),
            )
        )
    return gallery


def evaluate(
    observations: Sequence[Observation],
    methods: Sequence[str] = METHODS,
    threshold: int = DEFAULT_THRESHOLD,
    gallery_mode: str = "earlier",
) -> list[QueryResult]:
    if gallery_mode not in ("earlier", "other_surveys"):
        raise ValueError("gallery_mode must be 'earlier' or 'other_surveys'")
    reid = RuleBasedReIdentifier()
    results: list[QueryResult] = []
    for q in sorted(observations, key=lambda o: (o.observed_at, o.observation_id)):
        gallery = build_gallery(q, observations, gallery_mode)
        if not gallery:
            continue  # first survey: nothing to match against
        query = MatchQuery(
            embedding=q.embedding,
            shape=q.shape,
            taxon=q.taxon,
            plot_id=q.plot_id,
            depth_m=q.depth_m,
            landmarks=q.landmarks,
        )
        true_in = any(c.entity_id == q.true_entity_id for c in gallery)
        for method in methods:
            t0 = time.perf_counter()
            ranked = reid.rank(query, gallery, method)
            elapsed = (time.perf_counter() - t0) * 1000
            top = ranked[0] if ranked else None
            rank_of_true = next((s.rank for s in ranked if s.entity_id == q.true_entity_id), None)
            matched = top is not None and top.overall_score >= threshold
            decision = top.entity_id if matched and top else "NEW"
            if matched and true_in and decision == q.true_entity_id:
                outcome = "TP"
            elif matched:
                outcome = "FP"
            elif true_in:
                outcome = "FN"
            else:
                outcome = "TN"
            results.append(
                QueryResult(
                    observation_id=q.observation_id,
                    survey_id=q.survey_id,
                    method=method,
                    true_entity_id=q.true_entity_id,
                    true_in_gallery=true_in,
                    gallery_size=len(gallery),
                    top1_entity_id=top.entity_id if top else None,
                    top1_score=top.overall_score if top else None,
                    rank_of_true=rank_of_true,
                    decision=decision,
                    outcome=outcome,
                    time_ms=elapsed,
                    components_top1=dict(top.components) if top else {},
                )
            )
    return results


def _metrics(rows: Sequence[QueryResult]) -> dict[str, Any]:
    present = [r for r in rows if r.true_in_gallery]
    tp = sum(r.outcome == "TP" for r in rows)
    fp = sum(r.outcome == "FP" for r in rows)
    fn = sum(r.outcome == "FN" for r in rows)
    tn = sum(r.outcome == "TN" for r in rows)
    return {
        "n_queries": len(rows),
        "n_true_in_gallery": len(present),
        "n_new_entities": len(rows) - len(present),
        "top1_accuracy": (sum(r.rank_of_true == 1 for r in present) / len(present))
        if present
        else None,
        "top3_accuracy": (
            sum(r.rank_of_true is not None and r.rank_of_true <= 3 for r in present) / len(present)
        )
        if present
        else None,
        "precision": tp / (tp + fp) if tp + fp else None,
        "recall": tp / (tp + fn) if tp + fn else None,
        "true_matches": tp,
        "false_matches": fp,
        "missed_matches": fn,
        "correct_new": tn,
        "mean_time_ms": statistics.fmean(r.time_ms for r in rows) if rows else None,
    }


def _bootstrap(
    rows: Sequence[QueryResult], key: str, iterations: int, seed: int
) -> tuple[float | None, float | None]:
    """95% percentile interval from resampling whole surveys (cluster bootstrap)."""
    by_survey: dict[str, list[QueryResult]] = defaultdict(list)
    for r in rows:
        by_survey[r.survey_id].append(r)
    surveys = list(by_survey)
    if len(surveys) < 2:
        return None, None
    rng = random.Random(seed)
    values = []
    for _ in range(iterations):
        sample = [r for s in (rng.choice(surveys) for _ in surveys) for r in by_survey[s]]
        v = _metrics(sample)[key]
        if v is not None:
            values.append(v)
    if len(values) < iterations * 0.5:
        return None, None
    values.sort()
    return values[int(0.025 * len(values))], values[min(len(values) - 1, int(0.975 * len(values)))]


def _paired_difference(
    results: Sequence[QueryResult], a: str, b: str, iterations: int, seed: int
) -> dict[str, Any]:
    """Top-1 accuracy difference (b − a) on the same queries, with a survey bootstrap CI."""
    ra = {r.observation_id: r for r in results if r.method == a and r.true_in_gallery}
    rb = {r.observation_id: r for r in results if r.method == b and r.true_in_gallery}
    common = sorted(set(ra) & set(rb))
    if not common:
        return {"n": 0, "difference": None, "ci_low": None, "ci_high": None}
    diffs = [
        (ra[k].survey_id, int(rb[k].rank_of_true == 1) - int(ra[k].rank_of_true == 1))
        for k in common
    ]
    point = statistics.fmean(d for _, d in diffs)
    by_survey: dict[str, list[int]] = defaultdict(list)
    for s, d in diffs:
        by_survey[s].append(d)
    surveys = list(by_survey)
    lo = hi = None
    if len(surveys) >= 2:
        rng = random.Random(seed)
        boots = []
        for _ in range(iterations):
            sample = [d for s in (rng.choice(surveys) for _ in surveys) for d in by_survey[s]]
            boots.append(statistics.fmean(sample))
        boots.sort()
        lo, hi = boots[int(0.025 * len(boots))], boots[int(0.975 * len(boots)) - 1]
    # Discordant pairs for McNemar's exact test (two-sided).
    b_only = sum(1 for k in common if rb[k].rank_of_true == 1 and ra[k].rank_of_true != 1)
    a_only = sum(1 for k in common if ra[k].rank_of_true == 1 and rb[k].rank_of_true != 1)
    return {
        "n": len(common),
        "difference": point,
        "ci_low": lo,
        "ci_high": hi,
        "discordant_b_only": b_only,
        "discordant_a_only": a_only,
        "mcnemar_p": _mcnemar_exact(a_only, b_only),
    }


def _mcnemar_exact(a_only: int, b_only: int) -> float | None:
    n = a_only + b_only
    if n == 0:
        return None
    k = min(a_only, b_only)
    tail = sum(math.comb(n, i) for i in range(k + 1)) / 2**n
    return min(1.0, 2 * tail)


def pr_curve(results: Sequence[QueryResult], method: str) -> list[dict[str, Any]]:
    """Precision/recall as the decision threshold varies (from the stored top-1 scores)."""
    rows = [r for r in results if r.method == method]
    points = []
    for t in range(0, 101, 5):
        tp = fp = fn = 0
        for r in rows:
            matched = r.top1_score is not None and r.top1_score >= t
            if matched and r.true_in_gallery and r.top1_entity_id == r.true_entity_id:
                tp += 1
            elif matched:
                fp += 1
            elif r.true_in_gallery:
                fn += 1
        points.append(
            {
                "threshold": t,
                "precision": tp / (tp + fp) if tp + fp else None,
                "recall": tp / (tp + fn) if tp + fn else None,
                "false_matches": fp,
            }
        )
    return points


def summarize(
    observations: Sequence[Observation],
    results: Sequence[QueryResult],
    threshold: int,
    gallery_mode: str,
    bootstrap_iterations: int = 1000,
    seed: int = 7,
) -> dict[str, Any]:
    methods = [m for m in METHODS if any(r.method == m for r in results)]
    per_method = {}
    for m in methods:
        rows = [r for r in results if r.method == m]
        stats = _metrics(rows)
        lo, hi = _bootstrap(rows, "top1_accuracy", bootstrap_iterations, seed)
        stats["top1_ci"] = [lo, hi]
        lo, hi = _bootstrap(rows, "top3_accuracy", bootstrap_iterations, seed + 1)
        stats["top3_ci"] = [lo, hi]
        per_method[m] = stats
    review_times = [o.review_time_s for o in observations if o.review_time_s is not None]
    n_queries = len({r.observation_id for r in results})
    warnings = []
    if n_queries < MIN_QUERIES_FOR_CONCLUSIONS:
        warnings.append(
            f"Only {n_queries} evaluable queries: too few to draw conclusions "
            f"(collect at least {MIN_QUERIES_FOR_CONCLUSIONS}, ideally from several surveys)."
        )
    if any(o.synthetic for o in observations):
        warnings.append(
            "This dataset is SYNTHETIC. These numbers test the software, not the research question."
        )
    gt_sources = sorted({o.ground_truth_source or "unspecified" for o in observations})
    if "unspecified" in gt_sources:
        warnings.append("Some observations do not document how their ground truth was established.")
    if not any(o.embedding is not None for o in observations):
        warnings.append("No visual embeddings in the dataset: method A cannot use appearance.")
    return {
        "research_question": (
            "Does combining local reef position and visual appearance improve long-term coral "
            "re-identification compared with visual appearance alone?"
        ),
        "dataset": {
            "observations": len(observations),
            "surveys": len({o.survey_id for o in observations}),
            "entities": len({o.true_entity_id for o in observations}),
            "evaluable_queries": n_queries,
            "ground_truth_sources": gt_sources,
            "synthetic": any(o.synthetic for o in observations),
        },
        "protocol": {
            "gallery": gallery_mode,
            "split": "by survey (no observations from the query's own survey in its gallery)",
            "decision_threshold": threshold,
            "bootstrap": f"{bootstrap_iterations} survey-level resamples, 95% percentile interval",
            "scorer": "rule-based-v1 (fixed weights, no training on this dataset)",
        },
        "methods": per_method,
        "comparisons": {
            "C_minus_A_top1": _paired_difference(
                results, "APPEARANCE_ONLY", "COMBINED", bootstrap_iterations, seed
            ),
            "C_minus_B_top1": _paired_difference(
                results, "LOCATION_ONLY", "COMBINED", bootstrap_iterations, seed
            ),
        },
        "human_review_time_s": {
            "n": len(review_times),
            "mean": statistics.fmean(review_times) if review_times else None,
            "median": statistics.median(review_times) if review_times else None,
            "note": "Measured from proposal creation to the reviewer's decision; an upper bound on active review time."
            if review_times
            else "Not measured in this dataset.",
        },
        "warnings": warnings,
    }


# ── Export ───────────────────────────────────────────────────────────────────


def _fmt(v: Any) -> str:
    if v is None:
        return ""
    if isinstance(v, float):
        return f"{v:.4f}"
    return str(v)


def write_outputs(
    out_dir: str | Path,
    observations: Sequence[Observation],
    results: Sequence[QueryResult],
    summary: dict[str, Any],
) -> dict[str, str]:
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    per_query = out / "per_query.csv"
    with per_query.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow([
            "observation_id", "survey_id", "method", "true_entity_id", "true_in_gallery",
            "gallery_size", "top1_entity_id", "top1_score", "rank_of_true", "decision", "outcome",
            "time_ms", "visual", "shape", "taxonomy", "plot", "depth", "landmark",
        ])  # fmt: skip
        for r in results:
            c = r.components_top1
            w.writerow([
                r.observation_id, r.survey_id, r.method, r.true_entity_id, r.true_in_gallery,
                r.gallery_size, r.top1_entity_id, r.top1_score, r.rank_of_true, r.decision,
                r.outcome, f"{r.time_ms:.3f}",
                *(_fmt(c.get(k)) for k in ("visual", "shape", "taxonomy", "plot", "depth", "landmark")),
            ])  # fmt: skip
    summary_csv = out / "summary.csv"
    keys = [
        "n_queries", "n_true_in_gallery", "n_new_entities", "top1_accuracy", "top3_accuracy",
        "precision", "recall", "true_matches", "false_matches", "missed_matches", "correct_new",
        "mean_time_ms",
    ]  # fmt: skip
    with summary_csv.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["method", *keys, "top1_ci_low", "top1_ci_high", "top3_ci_low", "top3_ci_high"])
        for m, s in summary["methods"].items():
            w.writerow(
                [m, *(_fmt(s[k]) for k in keys), *(_fmt(x) for x in s["top1_ci"] + s["top3_ci"])]
            )
    pr_csv = out / "pr_curve.csv"
    with pr_csv.open("w", newline="") as f:
        w = csv.writer(f)
        w.writerow(["method", "threshold", "precision", "recall", "false_matches"])
        for m in summary["methods"]:
            for p in pr_curve(results, m):
                w.writerow(
                    [m, p["threshold"], _fmt(p["precision"]), _fmt(p["recall"]), p["false_matches"]]
                )
    summary_json = out / "summary.json"
    summary_json.write_text(json.dumps(summary, indent=2))
    report = out / "report.html"
    report.write_text(render_report(summary, {m: pr_curve(results, m) for m in summary["methods"]}))
    return {
        "per_query_csv": str(per_query),
        "summary_csv": str(summary_csv),
        "pr_curve_csv": str(pr_csv),
        "summary_json": str(summary_json),
        "report_html": str(report),
    }


COLORS = {"APPEARANCE_ONLY": "#3f9ae6", "LOCATION_ONLY": "#e4a21b", "COMBINED": "#2a8c8a"}


def _bar_chart(summary: dict[str, Any]) -> str:
    methods = list(summary["methods"])
    w, h, pad = 560, 260, 40
    group_w = (w - 2 * pad) / max(1, len(methods))
    parts = [
        f'<svg viewBox="0 0 {w} {h}" role="img" aria-label="Top-1 and top-3 accuracy by method">'
    ]
    for i in range(0, 101, 25):
        y = h - pad - (h - 2 * pad) * i / 100
        parts.append(f'<line x1="{pad}" x2="{w - pad}" y1="{y:.1f}" y2="{y:.1f}" class="grid"/>')
        parts.append(
            f'<text x="{pad - 6}" y="{y + 4:.1f}" text-anchor="end" class="tick">{i}%</text>'
        )
    for gi, m in enumerate(methods):
        s = summary["methods"][m]
        for bi, (key, ci_key, alpha) in enumerate(
            (("top1_accuracy", "top1_ci", 1.0), ("top3_accuracy", "top3_ci", 0.55))
        ):
            v = s[key]
            x = pad + gi * group_w + group_w * (0.18 + 0.33 * bi)
            bw = group_w * 0.3
            if v is None:
                parts.append(
                    f'<text x="{x + bw / 2:.1f}" y="{h - pad - 6}" text-anchor="middle" class="tick">n/a</text>'
                )
                continue
            bh = (h - 2 * pad) * v
            parts.append(
                f'<rect x="{x:.1f}" y="{h - pad - bh:.1f}" width="{bw:.1f}" height="{bh:.1f}" '
                f'fill="{COLORS[m]}" fill-opacity="{alpha}"><title>{key} {v:.1%}</title></rect>'
            )
            lo, hi = s[ci_key]
            if lo is not None and hi is not None:
                y1 = h - pad - (h - 2 * pad) * lo
                y2 = h - pad - (h - 2 * pad) * hi
                cx = x + bw / 2
                parts.append(
                    f'<line x1="{cx:.1f}" x2="{cx:.1f}" y1="{y1:.1f}" y2="{y2:.1f}" class="ci"/>'
                )
            parts.append(
                f'<text x="{x + bw / 2:.1f}" y="{h - pad - bh - 6:.1f}" text-anchor="middle" class="val">{v:.0%}</text>'
            )
        parts.append(
            f'<text x="{pad + gi * group_w + group_w / 2:.1f}" y="{h - pad + 18}" text-anchor="middle" class="label">'
            f"{html.escape(METHOD_LABELS[m])}</text>"
        )
    parts.append("</svg>")
    return "".join(parts)


def _pr_chart(curves: dict[str, list[dict[str, Any]]]) -> str:
    w, h, pad = 560, 300, 44
    sx = lambda r: pad + (w - 2 * pad) * r  # noqa: E731
    sy = lambda p: h - pad - (h - 2 * pad) * p  # noqa: E731
    parts = [f'<svg viewBox="0 0 {w} {h}" role="img" aria-label="Precision-recall curves">']
    for i in range(0, 101, 25):
        parts.append(
            f'<line x1="{sx(i / 100):.1f}" x2="{sx(i / 100):.1f}" y1="{pad}" y2="{h - pad}" class="grid"/>'
        )
        parts.append(
            f'<line x1="{pad}" x2="{w - pad}" y1="{sy(i / 100):.1f}" y2="{sy(i / 100):.1f}" class="grid"/>'
        )
        parts.append(
            f'<text x="{sx(i / 100):.1f}" y="{h - pad + 16}" text-anchor="middle" class="tick">{i}%</text>'
        )
        parts.append(
            f'<text x="{pad - 6}" y="{sy(i / 100) + 4:.1f}" text-anchor="end" class="tick">{i}%</text>'
        )
    parts.append(f'<text x="{w / 2}" y="{h - 6}" text-anchor="middle" class="label">Recall</text>')
    parts.append(
        f'<text x="12" y="{h / 2}" transform="rotate(-90 12 {h / 2})" text-anchor="middle" class="label">Precision</text>'
    )
    for m, pts in curves.items():
        xy = [
            (p["recall"], p["precision"])
            for p in pts
            if p["recall"] is not None and p["precision"] is not None
        ]
        if not xy:
            continue
        d = " ".join(
            f"{'M' if i == 0 else 'L'}{sx(r):.1f},{sy(p):.1f}"
            for i, (r, p) in enumerate(sorted(xy))
        )
        parts.append(f'<path d="{d}" fill="none" stroke="{COLORS[m]}" stroke-width="2.2"/>')
    for i, m in enumerate(curves):
        parts.append(
            f'<rect x="{w - pad - 150}" y="{pad + i * 18}" width="12" height="4" fill="{COLORS[m]}"/>'
        )
        parts.append(
            f'<text x="{w - pad - 132}" y="{pad + i * 18 + 6}" class="tick">{html.escape(METHOD_LABELS[m])}</text>'
        )
    parts.append("</svg>")
    return "".join(parts)


def _pct(v: Any) -> str:
    return "n/a" if v is None else f"{v:.1%}"


def render_report(summary: dict[str, Any], curves: dict[str, list[dict[str, Any]]]) -> str:
    ds = summary["dataset"]
    rows = []
    for m, s in summary["methods"].items():
        ci = s["top1_ci"]
        ci_txt = f" ({_pct(ci[0])}–{_pct(ci[1])})" if ci[0] is not None else ""
        time_txt = "" if s["mean_time_ms"] is None else f"{s['mean_time_ms']:.2f} ms"
        rows.append(
            f"<tr><td>{html.escape(METHOD_LABELS[m])}</td><td>{s['n_queries']}</td>"
            f"<td>{_pct(s['top1_accuracy'])}{ci_txt}</td><td>{_pct(s['top3_accuracy'])}</td>"
            f"<td>{_pct(s['precision'])}</td><td>{_pct(s['recall'])}</td>"
            f"<td>{s['false_matches']}</td><td>{s['missed_matches']}</td>"
            f"<td>{time_txt}</td></tr>"
        )
    comp = summary["comparisons"]["C_minus_A_top1"]
    if comp["difference"] is None:
        answer = "Not enough paired queries to compare methods C and A."
    else:
        ci = (
            f" (95% CI {comp['ci_low']:+.1%} to {comp['ci_high']:+.1%})"
            if comp["ci_low"] is not None
            else ""
        )
        p = (
            f", McNemar exact p = {comp['mcnemar_p']:.3g}"
            if comp.get("mcnemar_p") is not None
            else ""
        )
        verdict = (
            "The interval excludes zero, so in this dataset combining position and appearance changed "
            "top-1 accuracy."
            if comp["ci_low"] is not None and (comp["ci_low"] > 0 or comp["ci_high"] < 0)
            else "The interval includes zero, so this dataset does not show a reliable difference."
        )
        answer = (
            f"On {comp['n']} paired queries, top-1 accuracy changed by {comp['difference']:+.1%} "
            f"from method A to method C{ci}{p}. {verdict}"
        )
    warnings = "".join(f"<li>{html.escape(w)}</li>" for w in summary["warnings"])
    rt = summary["human_review_time_s"]
    rt_txt = (
        f"mean {rt['mean']:.1f} s, median {rt['median']:.1f} s over {rt['n']} decisions. {rt['note']}"
        if rt["mean"] is not None
        else rt["note"]
    )
    return f"""<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>Re-identification evaluation</title>
<style>
:root {{ --bg:#f7f9fb; --fg:#0b1a2a; --muted:#58697c; --panel:#fff; --border:#cfdae5; }}
@media (prefers-color-scheme: dark) {{ :root {{ --bg:#06121f; --fg:#e6eef6; --muted:#9fb1c3; --panel:#0a1a2b; --border:#1e3348; }} }}
body {{ font-family: -apple-system, system-ui, sans-serif; background: var(--bg); color: var(--fg); margin: 0; padding: 24px; line-height: 1.5; }}
main {{ max-width: 900px; margin: 0 auto; }}
section {{ background: var(--panel); border: 1px solid var(--border); border-radius: 12px; padding: 16px 20px; margin: 16px 0; }}
table {{ border-collapse: collapse; width: 100%; font-size: 14px; }} th, td {{ text-align: left; padding: 6px 8px; border-bottom: 1px solid var(--border); }}
.muted {{ color: var(--muted); }} .warn {{ color: #b7791f; }}
svg {{ width: 100%; height: auto; }} .grid {{ stroke: var(--border); }} .tick {{ font-size: 11px; fill: var(--muted); }}
.label {{ font-size: 12px; fill: var(--fg); }} .val {{ font-size: 11px; fill: var(--fg); }} .ci {{ stroke: var(--fg); stroke-width: 1.5; }}
</style></head><body><main>
<h1>Long-term coral re-identification: method comparison</h1>
<p class="muted">{html.escape(summary["research_question"])}</p>
{f'<section><h2>Read this first</h2><ul class="warn">{warnings}</ul></section>' if warnings else ""}
<section><h2>Answer from this dataset</h2><p>{html.escape(answer)}</p></section>
<section><h2>Results</h2>
<table><thead><tr><th>Method</th><th>Queries</th><th>Top-1 (95% CI)</th><th>Top-3</th><th>Precision</th><th>Recall</th><th>False matches</th><th>Missed matches</th><th>Time / query</th></tr></thead>
<tbody>{"".join(rows)}</tbody></table>
<p class="muted">Precision, recall, false and missed matches use a decision threshold of {summary["protocol"]["decision_threshold"]}/100. Scores are rule-based similarities, not probabilities.</p>
{_bar_chart(summary)}
</section>
<section><h2>Precision–recall as the threshold varies</h2>{_pr_chart(curves)}</section>
<section><h2>Human review time</h2><p>{html.escape(rt_txt)}</p></section>
<section><h2>Dataset and protocol</h2>
<p>{ds["observations"]} observations of {ds["entities"]} reef entities across {ds["surveys"]} surveys; {ds["evaluable_queries"]} queries had a non-empty gallery. Ground truth: {html.escape(", ".join(ds["ground_truth_sources"]))}.</p>
<ul>{"".join(f"<li><strong>{html.escape(k)}</strong>: {html.escape(str(v))}</li>" for k, v in summary["protocol"].items())}</ul>
</section>
<p class="muted">Generated by ReefChronicle's validation module. Raw per-query results are in per_query.csv.</p>
</main></body></html>
"""


def run(
    dataset_path: str | Path,
    out_dir: str | Path,
    threshold: int = DEFAULT_THRESHOLD,
    gallery_mode: str = "earlier",
    bootstrap_iterations: int = 1000,
) -> dict[str, Any]:
    observations = load_dataset(dataset_path)
    results = evaluate(observations, METHODS, threshold, gallery_mode)
    summary = summarize(observations, results, threshold, gallery_mode, bootstrap_iterations)
    files = write_outputs(out_dir, observations, results, summary)
    return {"summary": summary, "files": files}


# ── Synthetic data (software testing only) ───────────────────────────────────


def synthetic_dataset(
    path: str | Path,
    entities: int = 12,
    surveys: int = 4,
    plots: int = 3,
    dim: int = 32,
    appearance_noise: float = 0.6,
    seed: int = 1,
) -> Path:
    """Writes a clearly labelled SYNTHETIC dataset for exercising the pipeline.

    It is not data about real coral and must never be reported as a research result.
    """
    rng = np.random.default_rng(seed)
    path = Path(path)
    path.parent.mkdir(parents=True, exist_ok=True)
    emb_dir = path.parent / "embeddings"
    emb_dir.mkdir(exist_ok=True)
    base = {f"ENT-{i:03d}": rng.normal(size=dim) for i in range(entities)}
    plot_of = {e: f"P{(i % plots) + 1:02d}" for i, e in enumerate(base)}
    depth_of = {e: float(rng.uniform(5, 20)) for e in base}
    rows = []
    for s in range(surveys):
        date = f"2027-{1 + 3 * s:02d}-15T09:00:00Z"
        for e, vec in base.items():
            if rng.random() < 0.15:  # not every colony is seen on every survey
                continue
            obs_id = f"OBS-{s}-{e}"
            emb = vec + rng.normal(scale=appearance_noise, size=dim)
            np.save(emb_dir / f"{obs_id}.npy", emb.astype(np.float32))
            rows.append(
                {
                    "observation_id": obs_id,
                    "survey_id": f"S{s + 1}",
                    "observed_at": date,
                    "true_entity_id": e,
                    "plot_id": plot_of[e],
                    "depth_m": round(depth_of[e] + float(rng.normal(scale=0.7)), 2),
                    "embedding_path": f"embeddings/{obs_id}.npy",
                    "taxon": {"genus": "Acropora" if int(e[-1]) % 2 == 0 else "Porites"},
                    "landmarks": [f"pin-{plot_of[e]}"],
                    "ground_truth_source": "synthetic generator",
                    "synthetic": True,
                }
            )
    path.write_text(json.dumps(rows, indent=1))
    return path


def main(argv: Sequence[str] | None = None) -> int:
    import argparse

    p = argparse.ArgumentParser(
        prog="reefchronicle-validate",
        description="Compare appearance-only, location-only and combined coral re-identification.",
    )
    sub = p.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run", help="evaluate a dataset manifest (.json or .csv)")
    r.add_argument("dataset")
    r.add_argument("--out", required=True)
    r.add_argument("--threshold", type=int, default=DEFAULT_THRESHOLD)
    r.add_argument("--gallery", choices=("earlier", "other_surveys"), default="earlier")
    r.add_argument("--bootstrap", type=int, default=1000)
    g = sub.add_parser("synthetic", help="write a SYNTHETIC dataset for testing the software")
    g.add_argument("path")
    g.add_argument("--entities", type=int, default=12)
    g.add_argument("--surveys", type=int, default=4)
    g.add_argument("--noise", type=float, default=0.6)
    args = p.parse_args(argv)
    if args.cmd == "synthetic":
        out = synthetic_dataset(args.path, args.entities, args.surveys, appearance_noise=args.noise)
        print(f"wrote SYNTHETIC dataset {out} (software test data, not research results)")
        return 0
    res = run(args.dataset, args.out, args.threshold, args.gallery, args.bootstrap)
    for m, s in res["summary"]["methods"].items():
        print(f"{METHOD_LABELS[m]:24s} top1={_pct(s['top1_accuracy'])} top3={_pct(s['top3_accuracy'])} "
              f"precision={_pct(s['precision'])} recall={_pct(s['recall'])} FP={s['false_matches']} FN={s['missed_matches']}")  # fmt: skip
    for w in res["summary"]["warnings"]:
        print(f"WARNING: {w}")
    print(f"report: {res['files']['report_html']}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
