# 0016. BioCLIP 2 as the default taxonomy classifier

- Status: Accepted
- Date: 2026-12-19
- Supersedes: the taxonomy row of [ADR 0014](0014-model-defaults.md)

## Context

ADR 0014 made BioCLIP (ViT-B/16, TreeOfLife-10M) the default zero-shot classifier. BioCLIP 2
(`imageomics/bioclip-2`, ViT-L/14, TreeOfLife-200M, MIT) was added as an opt-in adapter and
compared with BioCLIP on 263 labelled live-coral photos from Wikimedia Commons, covering 42
coral and soft-coral taxa in two disjoint rounds (`services/ai-worker/scripts/coral_eval`,
results in docs/ai/models.md).

## Decision

`bioclip-2` is first in the taxonomy classifier order, so automatic selection uses it whenever it
is installed. `bioclip` remains the fallback and can be forced with
`REEFCHRONICLE_ADAPTER_TAXONOMY_CLASSIFIER=bioclip`. Prompts, rank aggregation and the display
rule are unchanged.

Evidence, for names shown at species, genus or family rank:

| Photo size | BioCLIP correct | BioCLIP 2 correct | Wrong claims (BioCLIP / BioCLIP 2) |
| ---------- | --------------- | ----------------- | ---------------------------------- |
| Full       | 32%             | 67%               | 137 / 57                           |
| 64 px      | 12%             | 40%               | 178 / 50                           |

The two rounds agreed (full size: 69% and 66% for BioCLIP 2, against 32% and 31%). On the one
real fish clip, BioCLIP 2 named the recorded species, _Balistoides viridescens_, where BioCLIP
said _Mola mola_.

## Consequences

- Download size rises from 600 MB to 1.6 GB, and per-crop time from about 0.26 s to 0.55 s on
  Apple M5 MPS. This is small next to tracking time.
- Existing installs keep using BioCLIP until BioCLIP 2 is installed. Identifications record the
  classifier id and checkpoint, so results from the two models stay distinguishable.
- The evidence comes from still photos labelled by Commons categories. Commons images may
  overlap the training data. Coral video, and expert-labelled data in particular, is still
  needed. Rerun `scripts/coral_eval` and the validation CLI when it is available.
- Both models are unreliable at video-crop size. Names stay `AI_UNVERIFIED` and are shown at the
  confident rank.

## Alternatives considered

- **Keep BioCLIP as the default:** smaller and faster, but its shown names were wrong about two
  times in three on coral photos.
- **Ensemble both models:** more complex, and there is no evidence it beats BioCLIP 2 alone.
