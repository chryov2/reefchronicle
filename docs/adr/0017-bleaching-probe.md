# 0017. A trained linear probe for possible-bleaching suggestions

- Status: Accepted
- Date: 2026-12-20
- Amends: "custom model training" in the out-of-scope list (CLAUDE.md, DEVELOPMENT_PROGRESS)

## Context

Divers asked whether ReefChronicle can flag coral health. Bleaching is the most visible sign
and the reef observation checklist already has a `possible_bleaching` field, filled by hand.

Zero-shot prompts were not good enough. On 28 bleached and 255 healthy hard-coral photos from
Wikimedia Commons (grouped cross-validation, near-duplicates kept together), the best prompt
set with BioCLIP 2 reached AUC 0.81 at 512 px and caught 5 of 28 bleached photos; a colour
heuristic reached 0.65. A logistic regression on BioCLIP 2 image features reached 0.88 on the
same photos.

Training models is out of scope for this version, and model weights are never committed.

## Decision

Allow one narrow exception: a **linear probe** (768 weights and a bias) on frozen BioCLIP 2
image features, shipped as `services/ai-worker/src/reefchronicle_worker/data/bleaching_probe.json`
(about 10 KB). It is reproducible: `scripts/bleaching/manifest.json` lists every photo with its
source, license and creator, `fetch.py` downloads them and `train.py` re-creates the file and
prints the evaluation. The file records the backbone revision, the manifest hash and the
evaluation.

It runs as the `bioclip-2-bleaching` adapter of a new `ConditionAssessor` role, on hard-coral
tracks only (coral, hard coral, branching, massive and plate coral; not soft coral, sea fans or
anemones). It shares the loaded BioCLIP 2 model with the classifier. The score is the sigmoid
of the mean logit over the track's representative crops; the flag is set at 0.5.

The result is a **suggestion**: stored on the encounter as `condition_suggestion`, always
`AI_UNVERIFIED`, shown as "AI: possible bleaching · unverified", and copied into a reef
observation's condition only when the user clicks **Apply**. A real run never uses the mock
assessor; without BioCLIP 2 installed the suggestion is absent and the run notes why.

Evaluation (`train.py`, 51 bleached and 256 healthy photos, 5-fold cross-validation repeated
10 times, near-duplicates in the same fold):

| Photo size | AUC              | Bleached caught | Healthy flagged |
| ---------- | ---------------- | --------------- | --------------- |
| 512 px     | 0.89 (0.86–0.91) | 34 of 51 (67%)  | 24 of 256 (9%)  |
| 64 px      | 0.92 (0.90–0.94) | 36 of 51 (71%)  | 20 of 256 (8%)  |

## Consequences

- About one bleached coral in three is missed and about one healthy coral in twelve is
  flagged. The UI says "possible" and never applies the flag itself.
- Labels were set by eye from openly licensed photos and are not expert-verified. Pale species,
  dead coral and coral under strong light are the known confusions.
- Still photos, not video: the probe needs re-checking on labelled reef video, ideally with
  expert labels (for example CoralWatch-style surveys), and retraining when they exist.
- Photos come from Wikimedia Commons and Openverse (mostly Flickr). Openverse's anonymous limit
  (about 10 searches a day) capped collection; an API key would allow more.
- Any further trained model needs its own ADR. This exception covers small heads on frozen,
  documented backbones whose training data and script are in the repository.

## Alternatives considered

- **Zero-shot prompts only:** no training, but too few bleached corals caught to be useful.
- **Colour thresholds:** simple and explainable, but confused by lighting, depth and sand.
- **Fine-tuning BioCLIP 2:** better in principle, but large weights, far more labelled data
  than exists, and a real training pipeline. Out of scope.
