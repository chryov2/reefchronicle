# 0014. Default model adapters (Apple Silicon first)

- Status: Accepted
- Date: 2026-12-19

## Context

Requirements ask for open-vocabulary detection, SAM 2-class segmentation and tracking, visual
embeddings and marine-specific classification, running locally, with documented licences and no
paid APIs, optimized for Apple Silicon while remaining CUDA compatible.

## Decision

Measured on an Apple M5 (MPS, torch 2.16, transformers 5.27) with CC BY 4.0 reef footage:

| Role        | Default                         | Alternative              | Why                                                   |
| ----------- | ------------------------------- | ------------------------ | ----------------------------------------------------- |
| Detector    | OWLv2 base (Apache-2.0)         | Grounding DINO tiny      | 0.41 s/frame vs 0.80, fewer double labels             |
| Segmenter   | SAM 2.1 hiera tiny (Apache-2.0) | —                        | 0.17 s/prompt, IoU 0.93                               |
| Tracker     | SAM 2.1 video propagation       | OpenCV optical flow      | masks per keyframe; flow is fast but boxes only       |
| Embeddings  | DINOv2 small (Apache-2.0)       | —                        | 0.02 s/batch                                          |
| Taxonomy    | BioCLIP (MIT) zero-shot         | BioCLIP 2, CLIP ViT-B/32 | trained on biology images; scores are uncalibrated    |
| Re-identify | Rule-based weighted scorer      | —                        | transparent component scores for the validation study |

All are adapters behind interfaces and can be switched with `REEFCHRONICLE_ADAPTER_<ROLE>`.
Downloads are explicit (`models.install`) and bounded by the catalogue's declared sizes.

## Consequences

- SAM 2 tracking dominates analysis time (about 15 GPU seconds per tracked second per
  encounter at 480 px); the UI exposes `max_tracks` and time ranges.
- BioCLIP rarely reaches species level on small crops; the display rule keeps names at the
  confident rank.
- CUDA paths are implemented but were not run on NVIDIA hardware during development.

## Addendum (2026-12-19)

BioCLIP 2 (`bioclip-2`, ViT-L/14, MIT) was added as an opt-in taxonomy classifier. On one
fish clip it named the recorded species where BioCLIP did not (see docs/ai/models.md). It has not
been measured on coral or across a dataset, so BioCLIP remains the automatic default until a
validation run on coral footage compares the two.

**Superseded for the taxonomy role by [ADR 0016](0016-bioclip-2-default.md):** BioCLIP 2 is now
the default classifier.
