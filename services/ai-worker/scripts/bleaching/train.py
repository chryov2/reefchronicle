"""Train and evaluate the possible-bleaching probe (ADR 0017).

    uv run --no-sync python scripts/bleaching/fetch.py <photo_dir>
    uv run --no-sync python scripts/bleaching/train.py <photo_dir> [--write]

Each labelled photo (``manifest.json``: ``bleached`` or ``healthy``, ``excluded`` photos
skipped) is centre-cropped, shrunk to 512 px and to 64 px (about a coral in a 720p frame)
and embedded with BioCLIP 2. A class-balanced logistic regression on those features is
scored by 5-fold cross-validation, repeated 10 times, with near-duplicate photos (cosine
> 0.9) kept in the same fold. ``--write`` fits on everything and writes
``src/reefchronicle_worker/data/bleaching_probe.json``.
"""

from __future__ import annotations

import datetime as dt
import hashlib
import json
import sys
from pathlib import Path

import numpy as np
from PIL import Image

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters.bioclip import load_open_clip

HERE = Path(__file__).resolve().parent
PROBE = HERE.parents[1] / "src" / "reefchronicle_worker" / "data" / "bleaching_probe.json"
SIZES = (512, 64)
SCALE = 10.0
L2 = 1e-3
THRESHOLD = 0.5
DUPLICATE_COSINE = 0.9


def load_image(path: Path, side: int) -> Image.Image:
    im = Image.open(path).convert("RGB")
    w, h = im.size  # centre 70%: the subject, less background
    im = im.crop((int(w * 0.15), int(h * 0.15), int(w * 0.85), int(h * 0.85)))
    im.thumbnail((side, side))
    return im


def embed(paths: list[Path], side: int, model, preprocess, device: str) -> np.ndarray:
    import torch

    out = []
    with torch.no_grad():
        for i in range(0, len(paths), 32):
            x = torch.stack([preprocess(load_image(p, side)) for p in paths[i : i + 32]])
            f = model.encode_image(x.to(device)).float()
            out.append((f / f.norm(dim=-1, keepdim=True)).cpu().numpy())
    return np.concatenate(out)


def fit(x: np.ndarray, y: np.ndarray) -> tuple[np.ndarray, float]:
    import torch

    xt = torch.tensor(x)
    yt = torch.tensor(y, dtype=torch.float32)
    w = torch.zeros(x.shape[1], requires_grad=True)
    b = torch.zeros(1, requires_grad=True)
    pos_weight = (yt == 0).sum() / (yt == 1).sum()
    opt = torch.optim.LBFGS([w, b], max_iter=200)

    def closure():
        opt.zero_grad()
        loss = (
            torch.nn.functional.binary_cross_entropy_with_logits(
                xt @ w * SCALE + b, yt, pos_weight=pos_weight
            )
            + L2 * (w**2).sum()
        )
        loss.backward()
        return loss

    opt.step(closure)
    return w.detach().numpy(), float(b.item())


def score(x: np.ndarray, w: np.ndarray, b: float) -> np.ndarray:
    return 1.0 / (1.0 + np.exp(-(x @ w * SCALE + b)))


def auc(s: np.ndarray, y: np.ndarray) -> float:
    p, n = s[y == 1], s[y == 0]
    return float(((p[:, None] > n[None]) + 0.5 * (p[:, None] == n[None])).mean())


def groups_of(x: np.ndarray) -> np.ndarray:
    sim = x @ x.T
    g = -np.ones(len(x), int)
    gid = 0
    for i in range(len(x)):
        if g[i] >= 0:
            continue
        stack, g[i] = [i], gid
        while stack:
            a = stack.pop()
            for j in np.where((sim[a] > DUPLICATE_COSINE) & (g < 0))[0]:
                g[j] = gid
                stack.append(j)
        gid += 1
    return g


def cross_validate(feats: dict[int, np.ndarray], y: np.ndarray, g: np.ndarray) -> dict:
    """Train on both sizes, test each size separately, folds by duplicate group."""
    res = {side: {"auc": [], "caught": [], "false_alarms": []} for side in feats}
    ng = g.max() + 1
    for rep in range(10):
        perm = np.random.default_rng(rep).permutation(ng)
        fold = np.zeros(ng, int)
        pos = [q for q in perm if y[g == q].any()]
        neg = [q for q in perm if not y[g == q].any()]
        for k, q in enumerate(pos):
            fold[q] = k % 5
        for k, q in enumerate(neg):
            fold[q] = k % 5
        scores = {side: np.zeros(len(y)) for side in feats}
        for k in range(5):
            test, train = fold[g] == k, fold[g] != k
            w, b = fit(
                np.concatenate([feats[s][train] for s in feats]),
                np.concatenate([y[train] for _ in feats]),
            )
            for side in feats:
                scores[side][test] = score(feats[side][test], w, b)
        for side in feats:
            s = scores[side]
            res[side]["auc"].append(auc(s, y))
            res[side]["caught"].append(int(((s >= THRESHOLD) & (y == 1)).sum()))
            res[side]["false_alarms"].append(int(((s >= THRESHOLD) & (y == 0)).sum()))
    return {
        f"{side}px": {
            "auc": round(float(np.mean(r["auc"])), 3),
            "auc_range": [round(min(r["auc"]), 3), round(max(r["auc"]), 3)],
            "caught": round(float(np.mean(r["caught"])), 1),
            "false_alarms": round(float(np.mean(r["false_alarms"])), 1),
        }
        for side, r in res.items()
    }


def main() -> int:
    root = Path(sys.argv[1])
    write = "--write" in sys.argv
    manifest_path = HERE / "manifest.json"
    manifest = json.loads(manifest_path.read_text("utf-8"))
    live = [m for m in manifest if not m.get("excluded")]
    missing = [m["file"] for m in live if not (root / m["file"]).exists()]
    if missing:
        print(f"{len(missing)} photos missing (run fetch.py first), e.g. {missing[:3]}")
        return 1
    y = np.array([1 if m["label"] == "bleached" else 0 for m in live])
    print(f"{int(y.sum())} bleached, {int((y == 0).sum())} healthy")

    models.configure_environment()
    device = hardware.select_device()
    spec = models.get("bioclip-2")
    model, preprocess, _ = load_open_clip(spec.repo_id, device)
    paths = [root / m["file"] for m in live]
    feats = {side: embed(paths, side, model, preprocess, device) for side in SIZES}
    g = groups_of(feats[512])
    print(f"{g.max() + 1} groups after merging near-duplicates")
    # The same photo labelled both ways (not just similar scenes): fix the manifest first.
    sim = feats[512] @ feats[512].T
    for i, j in zip(*np.nonzero(np.triu(sim > 0.97, 1)), strict=True):
        if y[i] != y[j]:
            print(f"same photo, both labels: {live[i]['file']} / {live[j]['file']}")
    evaluation = cross_validate(feats, y, g)
    for k, v in evaluation.items():
        print(
            f"{k:6} AUC {v['auc']:.2f} ({v['auc_range'][0]:.2f}-{v['auc_range'][1]:.2f})"
            f"  caught {v['caught']}/{int(y.sum())} bleached,"
            f" false alarms {v['false_alarms']}/{int((y == 0).sum())} healthy"
        )
    if not write:
        return 0
    w, b = fit(np.concatenate([feats[s] for s in SIZES]), np.concatenate([y for _ in SIZES]))
    digest = hashlib.sha256(manifest_path.read_bytes()).hexdigest()[:8]
    snapshot = spec.snapshot_path()
    probe = {
        "version": f"bleaching-probe-{dt.date.today():%Y%m%d}-{digest}",
        "backbone": spec.repo_id,
        "backbone_revision": snapshot.name if snapshot else None,
        "input": "track crops; training used centre 70% crops at 512 and 64 px",
        "scale": SCALE,
        "bias": round(b, 6),
        "threshold": THRESHOLD,
        "training": {
            "manifest": "scripts/bleaching/manifest.json",
            "manifest_sha256_8": digest,
            "bleached": int(y.sum()),
            "healthy": int((y == 0).sum()),
            "labels": "by eye from openly licensed photos; not expert-verified",
        },
        "evaluation": evaluation,
        "weights": [round(float(v), 6) for v in w],
    }
    PROBE.write_text(json.dumps(probe, indent=1) + "\n", "utf-8")
    print(f"wrote {PROBE} ({probe['version']})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
