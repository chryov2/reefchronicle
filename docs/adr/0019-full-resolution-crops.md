# 0019. Name animals from the original-resolution frame

- Status: Proposed
- Date: 2026-12-31

## Context

Detection and tracking use a small copy of each frame (720 px and 480 px on the longest side).
The crops for naming, embedding and coral condition were cut from the same 720 px copy. An
animal covering 9% of the frame width was 65 px wide there, against 346 px in a 4K original.

The photo test in `docs/ai/models.md` shows why this matters: names shown were right more often
at full size than at 64 px.

## Decision

`crops_for` cuts from the original frame. Boxes are normalized, so they need no conversion.
Crops are limited to 1024 px on the longest side (`MAX_CROP_SIDE`). Detection, tracking,
thumbnails and every threshold stay as they were.

## Consequences

- The crop size is tested on a synthetic 4K clip. **The effect on names is not measured yet.**
  Compare old and new names on real clips before accepting this.
- Embeddings of new crops may differ from those already stored. Check that look-alikes
  (ADR 0018) and reef matching still work between old and new analyses, or re-run old clips.
- The bleaching suggestion (ADR 0017) uses the same crops, so its threshold needs a new check.
- `max_side` no longer affects `classify_track` or `embed_track`.

## Alternatives considered

- **Raise `max_side` for everything.** Slows detection and tracking, which do not need it.
- **Store larger crops during tracking.** Saves a second read of the video, but writes more
  files and couples tracking to naming.
