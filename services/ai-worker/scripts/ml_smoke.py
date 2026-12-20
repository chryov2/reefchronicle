"""Exercise every real adapter once on local hardware and print timings.

Not a test: it needs installed weights and a real clip (fixtures/real). Use it to decide
which adapters work on a machine and whether they ran on the accelerator or fell back to CPU.

    uv run python scripts/ml_smoke.py [video_path] [t_s]
"""

from __future__ import annotations

import json
import sys
import time
import traceback
from pathlib import Path

from reefchronicle_worker import hardware, models
from reefchronicle_worker.adapters.registry import AdapterRegistry
from reefchronicle_worker.video import frame_at

DEFAULT_CLIP = (
    Path(__file__).resolve().parents[1] / "fixtures" / "real" / "titan_triggerfish_chesterfield.mp4"
)


def main() -> int:
    models.configure_environment()
    video = sys.argv[1] if len(sys.argv) > 1 else str(DEFAULT_CLIP)
    t_s = float(sys.argv[2]) if len(sys.argv) > 2 else 3.0
    print(json.dumps(hardware.info(), indent=1))
    frame = frame_at(video, t_s, max_side=720)
    print(f"frame {frame.t_s}s {frame.image.shape}")
    registry = AdapterRegistry()
    results: dict[str, dict] = {}

    def timed(name, fn):
        t0 = time.perf_counter()
        try:
            out = fn()
            dt = time.perf_counter() - t0
            results[name] = {"ok": True, "seconds": round(dt, 2), "summary": out}
            print(f"[ok]   {name}: {dt:.2f}s {out}")
        except Exception as exc:
            dt = time.perf_counter() - t0
            results[name] = {
                "ok": False,
                "seconds": round(dt, 2),
                "error": f"{type(exc).__name__}: {exc}",
            }
            print(f"[FAIL] {name}: {dt:.2f}s {type(exc).__name__}: {exc}")
            traceback.print_exc(limit=3)

    categories = ["fish", "turtle", "shark", "hard coral", "soft coral", "diver"]
    dets: list = []
    for det_id in ("grounding-dino", "owlv2"):

        def run_det(det_id=det_id):
            det = registry.instance("detector", det_id)
            det.load()
            t0 = time.perf_counter()
            found = det.detect(frame.image, categories, frame.t_s, frame.frame_index, 0.25)
            dt = time.perf_counter() - t0
            if det_id == "grounding-dino" or not dets:
                dets[:] = found
            return {
                "device": det.device,
                "inference_s": round(dt, 2),
                "detections": [
                    (d.category, round(d.score, 2), [round(v, 2) for v in d.box]) for d in found[:5]
                ],
                "notes": det.notes,
            }

        timed(f"detector:{det_id}", run_det)

    box = dets[0].box if dets else [0.3, 0.3, 0.3, 0.3]
    seg_mask = {}

    def run_seg():
        seg = registry.instance("segmenter", "sam2")
        seg.load()
        t0 = time.perf_counter()
        out = seg.segment(frame.image, box=box)
        seg_mask["mask"] = out.mask
        return {
            "device": seg.device,
            "inference_s": round(time.perf_counter() - t0, 2),
            "score": round(out.score, 3),
            "area": int(out.mask.sum()),
            "notes": seg.notes,
        }

    timed("segmenter:sam2", run_seg)

    def run_track():
        from reefchronicle_worker.adapters.base import Seed

        tr = registry.instance("tracker", "sam2-video")
        tr.load()
        t0 = time.perf_counter()
        frames = tr.track(
            video,
            Seed(t_s=frame.t_s, box=box),
            frame.t_s,
            frame.t_s + 2.0,
            max_side=720,
            chunk_frames=24,
        )
        dt = time.perf_counter() - t0
        vis = [f for f in frames if f.visible]
        return {
            "device": tr.device,
            "seconds": round(dt, 2),
            "frames": len(frames),
            "visible": len(vis),
            "fps": round(len(frames) / dt, 1) if dt else None,
            "notes": tr.notes,
        }

    timed("tracker:sam2-video", run_track)

    def run_flow():
        from reefchronicle_worker.adapters.base import Seed

        tr = registry.instance("tracker", "opencv-flow")
        t0 = time.perf_counter()
        frames = tr.track(
            video,
            Seed(t_s=frame.t_s, box=box),
            frame.t_s,
            frame.t_s + 2.0,
            max_side=720,
            chunk_frames=24,
        )
        dt = time.perf_counter() - t0
        return {
            "seconds": round(dt, 2),
            "frames": len(frames),
            "visible": sum(f.visible for f in frames),
        }

    timed("tracker:opencv-flow", run_flow)

    from reefchronicle_worker import geometry

    crop = geometry.crop(frame.image, box, pad=0.15)

    def run_embed():
        emb = registry.instance("embedding_extractor", "dinov2")
        emb.load()
        t0 = time.perf_counter()
        vec = emb.embed([crop, crop])
        return {
            "device": emb.device,
            "inference_s": round(time.perf_counter() - t0, 2),
            "dim": int(vec.shape[0]),
            "norm": round(float((vec**2).sum() ** 0.5), 3),
            "notes": emb.notes,
        }

    timed("embedder:dinov2", run_embed)

    for clf_id in ("bioclip", "bioclip-2", "clip"):
        if not registry.instance("taxonomy_classifier", clf_id).ready()[0]:
            continue  # optional classifier not installed

        def run_clf(clf_id=clf_id):
            clf = registry.instance("taxonomy_classifier", clf_id)
            clf.load()
            t0 = time.perf_counter()
            ident = clf.classify([crop], "fish")
            return {
                "device": clf.device,
                "inference_s": round(time.perf_counter() - t0, 2),
                "display": ident.display_name,
                "rank": ident.display_rank,
                "top3": [(a["scientific_name"], a["confidence"]) for a in ident.alternatives[:3]],
                "notes": clf.notes,
            }

        timed(f"classifier:{clf_id}", run_clf)

    print(json.dumps(results, indent=1, default=str))
    return 0 if all(r["ok"] for r in results.values()) else 1


if __name__ == "__main__":
    raise SystemExit(main())
