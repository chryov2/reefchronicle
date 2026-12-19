# AI architecture

Status: **design intent**. Phase 0 ships a mock worker (`health`/`shutdown` only), with no
models and no inference.

## Principles

1. AI output is a **claim**, never silently treated as verified scientific truth.
2. Domain logic depends on **adapter interfaces**, never on a specific model (SAM 2, Grounding
   DINO, ...). Models are swappable without schema changes.
3. All inference runs locally in `services/ai-worker` ([local-processing.md](local-processing.md)).
   No cloud AI.
4. Every output carries provenance and a verification state.

## Adapter interfaces (planned)

These live in the Python worker. Signatures are designed in Phase 1, together with the frame,
mask and track data types. Large tensors and images are exchanged by file path.

| Interface            | Responsibility                                                        | Likely first implementations              |
| -------------------- | --------------------------------------------------------------------- | ----------------------------------------- |
| `Detector`           | Find candidate objects (animals, coral, structures, divers) in frames | Open-vocabulary detector                  |
| `Segmenter`          | Masks for detected objects                                            | SAM 2 or equivalent                       |
| `Tracker`            | Follow objects through **one video** → Video Tracks                   | Segmenter-propagated tracking             |
| `TaxonomyClassifier` | Ranked taxa with per-rank confidence                                  | Marine-specific classifiers               |
| `EmbeddingExtractor` | Visual embeddings for similarity and re-identification                | General vision backbones                  |
| `ReIdentifier`       | Rank candidate Persistent Reef Entities for a new observation         | Embeddings + geometric/contextual scoring |

Each adapter reports its model family, exact checkpoint/version and parameters so results can
be traced and reproduced.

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

Classifiers return per-rank confidence. The UI shows the **most specific rank that meets the
display threshold**, not the top species guess.

```
Genus:   Acropora             89%
Species: Acropora millepora   41%
→ displayed as "Acropora sp."
```

Thresholds are configuration with provenance, not hard-coded constants.

## Cross-dive matching

Matching returns **ranked candidates with component scores**, never a single silent assignment.

```
COR-0027   overall 82%   UNVERIFIED
  visual appearance       89%
  shape                   76%
  taxonomy compatibility  95%
  plot compatibility     100%
  depth compatibility     84%
```

Users may explore unverified matches. They must be clearly labeled, and expert confirmation is
not required to view them.

## Verification states

`AI_UNVERIFIED` → `USER_CONFIRMED` → `COMMUNITY_REVIEWED` → `EXPERT_VERIFIED`, or `REJECTED`
from any state. Transitions are **appended** to review history with actor, role, time and
rationale. Earlier states are never overwritten
([ADR-0010](../adr/0010-provenance-and-verification.md)).

## Provenance (required on every derived observation)

- Source video (local identity: content hash plus path at processing time) and frame/timestamp
- Diver/user who processed it
- Model family and exact model/checkpoint/version, plus parameters
- Confidence (overall and per component/rank)
- Date generated
- Edits and review history, and current verification state
- Source of manually entered information (user, dive computer file, video metadata, ...)

## Taxonomy enrichment

- Provider adapters (for example WoRMS for names and classification, OBIS for occurrence
  context) behind an interface. The API caches responses for offline mirroring.
- **Never generate biological facts with a language model.** Every fact carries its source
  (provider, record ID, retrieval date).
- Unknown values are explicit: for example `lifespan: UNKNOWN`, not omitted or guessed.
- Not implemented in Phase 0: no external taxonomy API calls.
