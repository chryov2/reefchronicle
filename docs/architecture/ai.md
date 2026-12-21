# AI architecture

Status: **implemented in the local worker** (`services/ai-worker`). Real adapters run on
Apple Silicon (MPS) and CUDA; mock adapters cover tests and machines without weights. Model
sources, licences and measured performance: [docs/ai/models.md](../ai/models.md). Wire
protocol: [docs/ai/worker-protocol.md](../ai/worker-protocol.md).

## Principles

1. AI output is a **claim**, never silently treated as verified scientific truth.
2. Domain logic depends on **adapter interfaces**, never on a specific model (SAM 2, Grounding
   DINO, ...). Models are swappable without schema changes.
3. All inference runs locally in `services/ai-worker` ([local-processing.md](local-processing.md)).
   No cloud AI.
4. Every output carries provenance and a verification state.

## Adapter interfaces

Defined in `services/ai-worker/src/reefchronicle_worker/adapters/base.py`. Large tensors and
images never cross the protocol; jobs write artifacts to the workspace and return paths.

| Interface            | Responsibility                                                        | Implementations (id)                                                    |
| -------------------- | --------------------------------------------------------------------- | ----------------------------------------------------------------------- |
| `Detector`           | Find candidate objects (animals, coral, structures, divers) in frames | `owlv2` (default), `grounding-dino`, `mock`                             |
| `Segmenter`          | Mask for one object in one frame (box or point prompt)                | `sam2`, `mock`                                                          |
| `Tracker`            | Follow one object through **one video** → Video Track                 | `sam2-video` (mask propagation, chunked), `opencv-flow` (boxes), `mock` |
| `TaxonomyClassifier` | Ranked taxa with per-rank confidence                                  | `bioclip-2` (default), `bioclip`, `clip`, `mock`                        |
| `EmbeddingExtractor` | Visual embeddings for similarity and re-identification                | `dinov2`, `mock`                                                        |
| `ReIdentifier`       | Rank candidate Persistent Reef Entities for a new observation         | `rule-based` (appearance / location / combined weighting)               |
| `ConditionAssessor`  | Condition suggestions for hard-coral tracks (possible bleaching)      | `bioclip-2-bleaching` (linear probe, ADR 0017), `mock` (demo runs only) |

Selection (`adapters/registry.py`): a per-job override, else `REEFCHRONICLE_ADAPTER_<ROLE>`,
else `auto` = the first real adapter whose dependencies and weights are present, else the
mock. `adapters.list` reports the choice and why. Every adapter reports `family`,
`checkpoint`, `version`, `params`, `device` and `mock`, which jobs copy into each artifact's
`provenance`. Mock output is demonstration data and is stamped `"mock": true` everywhere
(`health.mock` is true whenever a core role would run with a mock).

## Pipeline (`analyze_video`)

```
sample frames by presentation time (OpenCV, CAP_PROP_POS_MSEC; default 1 fps, ≤ 720 px)
  → Detector on each sampled frame → class-agnostic NMS
  → group detections into encounters (same category, IoU/centre continuity, gap ≤ 3 s)
  → for each encounter: Tracker forward from its first detection; every later detection is a
      checkpoint (box IoU ≥ 0.5), and where the outline drifted, was lost or covers part of
      the animal, tracking restarts from that detection (≤ 4 times). If the outline instead
      matches another detection of the category at that moment, grouping chained a
      neighbour into the encounter: the tracker is trusted, no restart. Stretches that still
      disagree are hidden. A restart re-tracks only up to the next detection the earlier
      outline matched. Detections more than 4x from the encounter's median box area (a
      distant school boxed as one fish, a speck) are not checkpoints, and outline frames
      outside that size range are hidden. A reverse pass from the first detection covers
      the 1 s lead-in. Frames an earlier track already outlines are hidden.
      (largest installed SAM 2.1, ≤ 480 px, every n-th frame for ~5 tracked fps, ~2 for reef features,
      48-frame chunks, re-seeded by last mask)
      → tracks/<id>.json with per-frame bbox + smoothed, simplified polygon + RLE, thumbnail,
        detector_checks, detector_agreement, reseeds
  → describe: 5 representative crops → EmbeddingExtractor (.npy), shape descriptor from the
      best mask (Hu moments + contour ratios), TaxonomyClassifier → identification.json
  → analysis.json (encounters, tracks, identifications, provenance, timings, mock flag)
```

Every stage checkpoints (`checkpoint.json`), cancellation checkpoints immediately, and
`resume: true` continues from the last stage. Progress, partial results (tracks as they finish)
and the terminal state are events. An accelerator failure makes the adapter retry on CPU once
and note it in provenance; job failures carry `retryable`.

Single-purpose jobs cover the interactive paths: `segment_point` (click → mask), `track_object`
(manual seed → track, origin `MANUAL`), `classify_track`, `embed_track`, `match_candidates`,
`model_install`.

## Domain terminology

- **Video Track:** an object followed through a single video. Each track links to timestamps,
  frames and masks so the UI can jump to the encounter.
- **Animal Sighting:** a mobile animal observation during a dive. **Sightings on different
  dives are never assumed to be the same individual.** Individual re-identification of animals
  would be a separate, explicit, reviewable claim.
- **Persistent Reef Entity:** a stable reef object (coral colony, patch, restoration
  colony/frame, landmark) tracked across surveys. Entity ≠ observation: each survey produces a
  new observation record, linked by a reviewable match claim.

## Uncertainty in identification

Classifiers score leaf candidates from the curated taxon list (`data/marine_taxa.json`, 223
reef taxa resolved against WoRMS). `taxonomy.aggregate_ranks` sums leaf probabilities per rank
and displays the **most specific rank that meets the threshold** (0.6; species needs 0.7):

```
Genus:   Acropora             89%
Species: Acropora millepora   41%
→ displayed as "Acropora sp."
```

The scores are softmaxed model similarities, reported with `calibrated: false`; the UI must
never present them as validated probabilities. Thresholds are stored in the identification
payload so the decision is reproducible.

## Cross-dive matching

`RuleBasedReIdentifier` returns **ranked candidates with component scores** (visual cosine,
shape, taxonomy, plot, depth, landmark), never a single silent assignment:

```
COR-0027   overall 82/100   UNVERIFIED
  visual appearance       0.89
  shape                   0.76
  taxonomy compatibility  0.95
  plot compatibility      1.00
  depth compatibility     0.84
```

Three explicit weightings (`APPEARANCE_ONLY`, `LOCATION_ONLY`, `COMBINED`) exist so the
scientific-validation module can compare them on the same candidates. Missing components are
`null` and excluded from the weighted mean. Users may explore unverified matches; expert
confirmation is not required to view them.

## Verification states

`AI_UNVERIFIED` → `USER_CONFIRMED` → `COMMUNITY_REVIEWED` → `EXPERT_VERIFIED`, or `REJECTED`
from any state. Transitions are **appended** to review history with actor, role, time and
rationale. Earlier states are never overwritten
([ADR-0010](../adr/0010-provenance-and-verification.md)).

## Provenance (required on every derived observation)

- Source video (local identity: content hash plus path at processing time) and frame/timestamp
- Diver/user who processed it
- Model family and exact model/checkpoint/version, plus parameters and device
- Confidence (overall and per component/rank), `mock` flag
- Date generated
- Edits and review history, and current verification state
- Source of manually entered information (user, dive computer file, video metadata, ...)

## Taxonomy enrichment

- Provider adapters (for example WoRMS for names and classification, OBIS for occurrence
  context) behind an interface. The API caches responses for offline mirroring.
- **Never generate biological facts with a language model.** Every fact carries its source
  (provider, record ID, retrieval date).
- Unknown values are explicit: for example `lifespan: UNKNOWN`, not omitted or guessed.
- The worker ships only the candidate list; biological facts are fetched by the desktop/API
  taxonomy module, not by the worker.
