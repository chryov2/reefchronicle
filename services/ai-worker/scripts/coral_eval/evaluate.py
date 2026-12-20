"""Compare taxonomy classifiers on labelled coral photos, at full size and shrunk to 64 px
(about the size of a coral in a 720p video frame).

Usage: uv run --no-sync python scripts/coral_eval/evaluate.py <photo_dir> [classifier ...]
Default classifiers: bioclip bioclip-2 (they must be installed).

Labels are Wikimedia Commons categories, not expert-verified; photos marked `excluded` in the
manifest (drawings, microscopy, museum specimens) are skipped.
"""

from __future__ import annotations

import json
import sys
from collections import defaultdict
from pathlib import Path

import cv2

from reefchronicle_worker.adapters.registry import AdapterRegistry
from reefchronicle_worker.taxonomy import load_taxa

SPECIFIC = ("species", "genus", "family")


def shrink(img, side: int):
    h, w = img.shape[:2]
    s = side / max(h, w)
    return cv2.resize(
        img, (max(1, round(w * s)), max(1, round(h * s))), interpolation=cv2.INTER_AREA
    )


def main() -> int:
    root = Path(sys.argv[1])
    clf_ids = sys.argv[2:] or ["bioclip", "bioclip-2"]
    manifest = [
        m for m in json.loads((root / "manifest.json").read_text()) if not m.get("excluded")
    ]
    taxa = load_taxa()
    registry = AdapterRegistry()
    clfs = {i: registry.instance("taxonomy_classifier", i) for i in clf_ids}
    rows = []
    for m in manifest:
        bgr = cv2.imread(str(root / m["file"]))
        if bgr is None:
            continue
        rgb = bgr[:, :, ::-1].copy()
        truth = taxa.find(m["label"])
        for size, img in (("full", shrink(rgb, 512)), ("64px", shrink(rgb, 64))):
            for cid, clf in clfs.items():
                ident = clf.classify([img], m["category"])
                top = ident.alternatives[0]["scientific_name"] if ident.alternatives else None
                top_t = taxa.find(top) if top else None
                rank = ident.display_rank
                shown = ident.display_name.split(" (")[0].replace(" sp.", "")
                rows.append(
                    {
                        "file": m["file"],
                        "label": m["label"],
                        "size": size,
                        "clf": cid,
                        "top": top,
                        "species": top == m["label"],
                        "genus": bool(top_t and top_t.name_at("genus") == truth.name_at("genus")),
                        "family": bool(
                            top_t and top_t.name_at("family") == truth.name_at("family")
                        ),
                        "shown": ident.display_name,
                        "shown_rank": rank,
                        "shown_ok": None if rank is None else shown == (truth.name_at(rank) or ""),
                    }
                )
    (root / "results.json").write_text(json.dumps(rows, indent=1))

    groups = defaultdict(list)
    for r in rows:
        groups[(r["size"], r["clf"])].append(r)
    print(f"{len(manifest)} photos, {len({m['label'] for m in manifest})} species")
    print("size  classifier  top-1 sp/genus/family   specific names shown  correct  wrong")
    for (size, cid), rs in sorted(groups.items()):
        n = len(rs)
        acc = "/".join(f"{100 * sum(r[k] for r in rs) / n:.0f}%" for k in SPECIFIC)
        claims = [r for r in rs if r["shown_rank"] in SPECIFIC]
        ok = sum(1 for r in claims if r["shown_ok"])
        print(
            f"{size:5} {cid:10}  {acc:>20}   {len(claims):4}/{n:<4}"
            f"            {ok:4} ({100 * ok / max(1, len(claims)):.0f}%)  {len(claims) - ok:4}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
