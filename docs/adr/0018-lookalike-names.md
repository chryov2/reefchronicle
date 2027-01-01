# 0018. Applying a person's identification to look-alike encounters

- Status: Accepted
- Date: 2026-12-20

## Context

A school or a reef patch gives many encounters of the same kind of animal in one video. The
classifier often names some of them to species and leaves others at class or family. For
example, in the library's run of the 13 s bannerfish clip, 5 of 12 bannerfish encounters showed
"Teleostei (class)". Reviewing each one separately is slow. People asked for the AI to be "more
confident".

Two ways to use the person's reviews were measured:

1. **Reference examples added to the classifier** (Tip-Adapter style, training-free). Each
   confirmed identification's BioCLIP 2 features nudge similar crops toward that name.
   - On the 261 labelled coral photos (one or two simulated confirmations per species, tuned
     on one collection round and tested on the other), correct names for confirmed species
     rose from about 60% to 64–73% at 512 px. At 64 px (video-crop size) there was no gain.
   - Look-alike species without confirmations got up to 3 points more wrong names.
   - On the bannerfish clip, two confirmations changed 2 of 15 other fish encounters.
2. **Appearance similarity between encounters of one video.** This uses the DINOv2 embedding
   the worker already stores per track.
   - On the same clip, other bannerfish scored 0.87–0.98 against two named ones. One
     motion-blurred bannerfish scored 0.62, and the other fish scored 0.11–0.60.
   - On the library's own run of the clip, naming one bannerfish found 10 encounters at 0.84
     or above. All 10 were bannerfish. None of the corals, the dark fish or the blurred
     encounters scored above 0.64.

## Decision

After a person confirms or corrects an encounter's identification, the inspector and the
Sightings screen offer that name for look-alike encounters. The Sightings screen does not offer
names broader than family. A look-alike must be in the same video, be unreviewed
(`AI_UNVERIFIED`) and not be demonstration data, and its cosine similarity of track embeddings
must be at least `MIN_SIMILARITY = 0.8`. The list is sorted by similarity. Every look-alike is
ticked by default, shows its thumbnail and can be jumped to. Nothing is named until the person
clicks.

Each applied encounter gets the following, all append-only:

- A new identification that copies the source's taxon, ranks, names and AphiaID. Its
  `source` is `USER` (or `REVIEWER` in expert mode), and its state is `USER_CONFIRMED` (or
  `EXPERT_VERIFIED`).
- A rationale naming the source time and the similarity.
- A review row.
- A `REVIEWED` provenance event with `action: "apply_lookalike"`, the source encounter and
  identification ids, and the similarity.

Only a name a person entered or confirmed can be applied, never an AI proposal. The AI
proposal stays in the history.

Option 1 is not shipped: its gain is small and it adds wrong names for look-alikes nobody
confirmed.

## Consequences

- One review can name a whole school. Each name is still a person's decision, recorded as
  such and traceable to the encounter they looked at.
- Ticking a list is less careful than reviewing each encounter. The panel says that matching
  is on appearance only. The default threshold was chosen on one clip.
- The threshold applies to the stored DINOv2 embedding. A different embedder needs it
  re-measured. Encounters whose embeddings differ in length, or that have no embedding (for
  example drawn boxes), are never offered.
- This does not make the models themselves more accurate. Fine-tuning remains out of scope.

## Alternatives considered

- **Reference examples in the classifier:** measured above and not shipped.
- **Across a whole dive or library:** the evidence is within one video, where lighting and
  individuals match. This can be widened once it has been measured.
- **Apply without a review list:** rejected. Each name must be a deliberate choice.
