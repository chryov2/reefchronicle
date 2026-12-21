# Models: sources, licenses, installation, hardware notes

The worker never downloads weights implicitly. Every adapter loads with
`local_files_only=True` and reports `model_unavailable` until the user installs the model
through the worker (`models.install`) or the CLI. Downloads are bounded by the catalogue's
declared size (`services/ai-worker/src/reefchronicle_worker/models.py`).

## Where models live

`REEFCHRONICLE_MODELS_DIR` (default: `~/Library/Application Support/org.reefchronicle.desktop/models`
on macOS, `%LOCALAPPDATA%\org.reefchronicle.desktop\models` on Windows,
`$XDG_DATA_HOME/reefchronicle/models` elsewhere). The worker sets `HF_HOME`/`HF_HUB_CACHE`
under it, so nothing else on the machine is touched. Delete the directory to uninstall everything.

## Catalogue

| id                       | Role                          | Model / checkpoint                                                                              | License    | Size (approx.) | Notes                                                                 |
| ------------------------ | ----------------------------- | ----------------------------------------------------------------------------------------------- | ---------- | -------------- | --------------------------------------------------------------------- |
| `owlv2-base`             | detector (default)            | [google/owlv2-base-patch16-ensemble](https://huggingface.co/google/owlv2-base-patch16-ensemble) | Apache-2.0 | 620 MB         | Open-vocabulary; text queries built from the configured categories    |
| `grounding-dino-tiny`    | detector                      | [IDEA-Research/grounding-dino-tiny](https://huggingface.co/IDEA-Research/grounding-dino-tiny)   | Apache-2.0 | 700 MB         | Alternative; phrases joined with periods                              |
| `sam2.1-hiera-tiny`      | segmenter + tracker           | [facebook/sam2.1-hiera-tiny](https://huggingface.co/facebook/sam2.1-hiera-tiny)                 | Apache-2.0 | 160 MB         | Promptable masks; streaming video propagation in bounded chunks       |
| `sam2.1-hiera-small`     | tracker (recommended)         | [facebook/sam2.1-hiera-small](https://huggingface.co/facebook/sam2.1-hiera-small)               | Apache-2.0 | 190 MB         | Steadier outlines; used instead of tiny when installed (see below)    |
| `sam2.1-hiera-base-plus` | tracker                       | [facebook/sam2.1-hiera-base-plus](https://huggingface.co/facebook/sam2.1-hiera-base-plus)       | Apache-2.0 | 330 MB         | Steadiest; used instead of the others when installed; slowest         |
| `dinov2-small`           | embedding_extractor           | [facebook/dinov2-small](https://huggingface.co/facebook/dinov2-small)                           | Apache-2.0 | 90 MB          | 384-D L2-normalized embeddings (CLS + mean patch)                     |
| `bioclip`                | taxonomy_classifier           | [imageomics/bioclip](https://huggingface.co/imageomics/bioclip) (open_clip, ViT-B/16)           | MIT        | 600 MB         | Zero-shot over `data/marine_taxa.json` using full taxonomic strings   |
| `bioclip-2`              | taxonomy_classifier (default) | [imageomics/bioclip-2](https://huggingface.co/imageomics/bioclip-2) (open_clip, ViT-L/14)       | MIT        | 1.6 GB         | TreeOfLife-200M; same prompts; safetensors only (no duplicate `.bin`) |
| `clip-vit-b-32`          | taxonomy_classifier           | [openai/clip-vit-base-patch32](https://huggingface.co/openai/clip-vit-base-patch32)             | MIT        | 610 MB         | Fallback classifier (PyTorch `.bin` weights)                          |

No model is required for the mock adapters or for the test-suite. The rule-based
`ReIdentifier` and the OpenCV optical-flow box tracker need no weights.

Taxon candidates come from `services/ai-worker/src/reefchronicle_worker/data/marine_taxa.json`
(223 reef taxa; names, AphiaIDs and classification resolved from
[WoRMS](https://www.marinespecies.org), CC BY 4.0, by `scripts/build_marine_taxa.py`).

## Install

```sh
cd services/ai-worker
uv sync --extra ml                                   # torch, transformers, open_clip, ...
uv run reefchronicle-worker --list-models
uv run reefchronicle-worker --install owlv2-base sam2.1-hiera-tiny dinov2-small bioclip-2
# steadier tracked outlines (recommended; tiny is still needed for single-frame masks)
uv run reefchronicle-worker --install sam2.1-hiera-small
# optional alternatives
uv run reefchronicle-worker --install grounding-dino-tiny clip-vit-b-32
```

From the desktop app the same happens through the protocol (`models.list`, `models.install`
→ a `model_install` job with progress events).

Adapter selection is automatic (first real adapter with installed weights, otherwise mock;
for the tracker, the largest installed SAM 2.1).
Override per role with `REEFCHRONICLE_ADAPTER_DETECTOR=grounding-dino`,
`…_SEGMENTER`, `…_TRACKER` (`sam2-video-base-plus`, `sam2-video-small`, `sam2-video`,
`opencv-flow`, `mock`), `…_TAXONOMY_CLASSIFIER`
(`bioclip-2`, `bioclip`, `clip`, `mock`), `…_EMBEDDING_EXTRACTOR` (`dinov2`, `mock`),
`…_CONDITION_ASSESSOR` (`bioclip-2-bleaching`, `mock`), or per job (`params.detector`,
`segmenter`, `tracker`, `classifier`, `embedder`, `condition_assessor`).

## Hardware

Device order: CUDA → Apple MPS → CPU. Force with `REEFCHRONICLE_DEVICE=cpu|mps|cuda`.
`PYTORCH_ENABLE_MPS_FALLBACK=1` is set so unsupported Metal ops fall back per-op. If an
adapter raises an accelerator error (OOM, Metal/CUDA failure) it reloads itself on CPU once and
records `cpu_fallback: …` in the track/identification `notes`; the job's failure payload carries
`retryable: true` when a whole job should be retried.

### Verified on Apple M5 (24 GB, macOS, torch 2.16.0, transformers 5.27.1), 2026-12-19

Measured with `uv run python scripts/ml_smoke.py` on a 1080p CC BY 4.0 reef clip
(`fixtures/real/ATTRIBUTION.md`), frames downscaled to 720 px:

| Adapter                  | Device | Load + first call | Steady inference         | Result                                                         |
| ------------------------ | ------ | ----------------- | ------------------------ | -------------------------------------------------------------- |
| OWLv2 detector           | mps    | 0.8 s             | 0.41 s / frame           | Clean `fish` boxes (0.63–0.70) on two fish                     |
| Grounding DINO tiny      | mps    | 2.4 s             | 0.80 s / frame           | Same boxes but labelled both `turtle` and `shark` at 0.35–0.39 |
| SAM 2.1 segmenter        | mps    | 0.4 s             | 0.17 s / prompt          | IoU score 0.93 on a box prompt                                 |
| SAM 2.1 video tracker    | mps    | —                 | ≈1.7 frames / s (720 px) | 51/51 frames visible over 2 s                                  |
| OpenCV flow box tracker  | cpu    | —                 | ≈200 frames / s          | boxes only                                                     |
| DINOv2 small embeddings  | mps    | 0.1 s             | 0.02 s / crop batch      | 384-D unit vector                                              |
| BioCLIP classifier       | mps    | 1.8 s             | 0.26 s / crop            | Honest `Teleostei (class)` on a small fish crop                |
| CLIP ViT-B/32 classifier | mps    | 0.8 s             | 0.30 s / crop            | `Teleostei (class)`                                            |
| BioCLIP 2 classifier     | mps    | 4.8 s             | 0.55 s / crop            | `Epinephelidae (family)` on the same crop (see below)          |

**BioCLIP vs BioCLIP 2** (2026-12-19, same Apple M5 / MPS). Nine OWLv2 fish crops at 3, 8 and
15 s of `titan_triggerfish_chesterfield.mp4`, whose source (Ifremer) records _Balistoides
viridescens_. On the two largest crops (≈70×45 px) BioCLIP answered _Mola mola_ at 0.66–0.99, which
is wrong, and BioCLIP 2 answered _Balistoides viridescens_ (0.90) and _Balistoides sp._ (0.56). On a
third crop, both said _Mola mola_. BioCLIP named _Odonus niger_ (0.99) where BioCLIP 2 stayed at
`Teleostei`. All crops under 30 px stayed at class level for both. This is one clip of fish, with
no coral, which is a sanity check rather than a validation. The coral photo evaluation below
made BioCLIP 2 the default (ADR 0016). It is about 2× slower per crop and the download is
1.6 GB; BioCLIP is used automatically when BioCLIP 2 is not installed, or with
`REEFCHRONICLE_ADAPTER_TAXONOMY_CLASSIFIER=bioclip`.

**Coral photos** (2026-12-19, `scripts/coral_eval`). The test set is 261 CC and public-domain
photos of live coral from Wikimedia Commons: 42 of the 44 coral and soft-coral taxa in the
candidate list, labelled by their Commons species category. It was collected in two rounds that
share no photos (140 and 123). Drawings, microscopy, museum specimens, paper figures, photos
whose subject is a fish or shrimp, and one image filed under two species on Commons (51 in all)
are marked `excluded` in the manifest. Each photo was
classified within its category, once at full size and once shrunk to 64 px, which is about the
size of a coral in a 720p frame.

| Classifier | Size  | Top-1 species / genus / family | Specific name shown¹ | Shown name correct | Shown name wrong |
| ---------- | ----- | ------------------------------ | -------------------- | ------------------ | ---------------- |
| BioCLIP    | full  | 24% / 30% / 39%                | 201 of 261           | 64 (32%)           | 137              |
| BioCLIP 2  | full  | 40% / 49% / 54%                | 173 of 261           | 116 (67%)          | 57               |
| BioCLIP    | 64 px | 9% / 15% / 26%                 | 200 of 261           | 24 (12%)           | 176              |
| BioCLIP 2  | 64 px | 18% / 23% / 29%                | 83 of 261            | 33 (40%)           | 50               |

¹ The app showed a species, genus or family. In the other cases it showed only "Scleractinia
(order)" or something coarser.

The two rounds agree. On full-size photos, BioCLIP 2's shown names were correct 69% of the time
in round 1 and 66% in round 2, against BioCLIP's 32% and 31%.

Results:

- BioCLIP 2 is more accurate at every rank.
- When BioCLIP 2 shows a specific name, that name is right about twice as often as BioCLIP's.
- BioCLIP 2 makes about a third as many wrong specific claims.
- Each model has a favourite wrong guess. BioCLIP over-predicts _Favites_ (24 guesses, 8 right)
  and _Euphyllia_. BioCLIP 2 over-predicts _Heliopora_ (18 guesses).
- Neither model is reliable at video-crop size.

Caveats:

- The labels are Commons categories, not expert identifications.
- There are about 3 photos per species, so per-genus numbers are noise.
- These are still photos, not video frames.
- Commons images may be in either model's training data (TreeOfLife draws on EOL, which uses
  Commons). This could flatter both models, and BioCLIP 2's 200M-image set more.

Reproduce:

```sh
uv run --no-sync python scripts/coral_eval/fetch.py /tmp/coral
uv run --no-sync python scripts/coral_eval/evaluate.py /tmp/coral bioclip bioclip-2
```

End-to-end `analyze_video` on the full 18.9 s / 1080p clip with defaults (auto adapters =
OWLv2 + SAM 2.1 video + DINOv2 + BioCLIP, 1 fps sampling, 6 tracks, `track_fps=5`,
`track_max_side=480`): 255 detections, 6 encounters, **303 s wall-clock** (detect 11 s, track
283 s, describe 8 s). Tracking dominates at about 15 s of GPU time per second of tracked
footage per encounter; identifications on small reef fish stayed at class/order level
(`Teleostei`, `Tetraodontiformes`), which is the intended honest behaviour.

Every adapter ran on MPS without CPU fallback. Decisions taken from these numbers:

- **OWLv2 is the default detector.** With ~20 reef categories in a single prompt it separated
  labels better and ran twice as fast as Grounding DINO tiny on this hardware. Grounding DINO
  remains available (`detector: grounding-dino`).
- **Class-agnostic NMS** (IoU ≥ 0.7) runs on every detected frame so one object labelled under
  several categories becomes one encounter.
- **Tracking is the expensive stage.** The pipeline tracks at `track_max_side=480` and
  `track_fps=5` (`reef_track_fps=2` for corals and other reef features, which only move with
  the camera; every n-th decoded frame) in `chunk_frames=48` chunks; the UI interpolates
  overlays between keyframes. Expect roughly 0.5–1 min of GPU time per minute of encounter
  footage on an M-series Mac; the desktop shows progress and the job can be cancelled and
  resumed.

**Tracker size and resolution** (2026-12-20, Apple M5 / MPS). The 13 s bannerfish clip
(`Tropical_Fish_Banner_Fish_on_Coral_Reef.mp4`, 20 tracks) analysed with the defaults, then
with one setting changed. "Wrong" counts shown outlines that match no detection of their
category (IoU < 0.3) at the 1 fps detection times. "Covered" counts detections (score ≥ 0.3)
with an outline at IoU ≥ 0.5. "Big jumps" are steps between consecutive shown keyframes
(≤ 0.6 s apart) where the outline's area changes by more than 1.5×.

| Run                        | Tracking | Wrong     | Fish covered | Coral covered | Big jumps |
| -------------------------- | -------- | --------- | ------------ | ------------- | --------- |
| SAM 2.1 tiny (before)      | 633 s    | 11 of 152 | 69%          | 85%           | 8.0%      |
| SAM 2.1 small              | 753 s    | 8 of 147  | 71%          | 85%           | 7.3%      |
| SAM 2.1 base-plus          | 932 s    | 7 of 149  | 71%          | 85%           | 6.2%      |
| tiny, `track_max_side=720` | 688 s    | 9 of 154  | 67%          | 85%           | 8.2%      |
| tiny, `sample_fps=2`       | 751 s    | 13 of 169 | 75%          | 70%           | 9.5%      |

Side by side on the same frames, tiny kept an outline around open water for several seconds
and dropped one fish; small and base-plus did neither and looked alike. Median frame-to-frame
size and position change was the same for all three (about 7% and 9% of the box per 0.2 s);
the larger models mainly remove the worst jumps (90th-percentile size change 0.31 → 0.30 →
0.28). Tracking at 720 px was slower without helping. Detecting twice a second outlined more
fish but gave more wrong and jumpier outlines (more checkpoints, more restarts) and fewer coral
tracks (fish filled the 20 track slots). So 480 px and 1 fps stay; the largest installed SAM 2.1
tracks, and `sam2.1-hiera-small` is the recommended install. One clip, one run each: treat the
differences as indicative.

## Coral condition: possible bleaching

`bioclip-2-bleaching` (role `condition_assessor`, ADR 0017) is not a separate download: it is
a 768-weight linear probe, `src/reefchronicle_worker/data/bleaching_probe.json`, applied to
BioCLIP 2 image features of a hard-coral track's representative crops. It is available whenever
`bioclip-2` is installed and reuses the loaded model. Its output is a suggestion
(`condition_suggestion`, `AI_UNVERIFIED`) that the user may apply to a reef observation.

Training data (`scripts/bleaching/manifest.json`): 51 bleached and 256 healthy hard-coral
photos. Bleached photos come from Wikimedia Commons (`Category:Coral bleaching` and title
searches) and Openverse (mostly Flickr); healthy ones are the live-coral photos of
`scripts/coral_eval`, minus six that look pale. All are CC BY, CC BY-SA, CC0 or public domain;
license and creator are listed per photo. Maps, slides, aerial shots, nurseries, people, dead
skeletons and mixed scenes were excluded. Labels were set by eye and are not expert-verified.

Evaluation (2026-12-20, `train.py`; 5-fold cross-validation repeated 10 times, photos with
image-feature cosine > 0.9 kept in the same fold, centre 70% crop):

| Method                         | Size   | AUC  | Bleached caught | Healthy flagged |
| ------------------------------ | ------ | ---- | --------------- | --------------- |
| Linear probe (shipped)         | 64 px  | 0.92 | 36 of 51 (71%)  | 20 of 256 (8%)  |
| Linear probe (shipped)         | 512 px | 0.89 | 34 of 51 (67%)  | 24 of 256 (9%)  |
| BioCLIP 2 zero-shot prompts \* | 512 px | 0.81 | 5 of 28         | 7 of 255        |
| Colour (pale, unsaturated) \*  | 512 px | 0.65 | 10 of 28        | 38 of 255       |

\* Earlier, smaller set (28 bleached, 255 healthy).

The most confident false alarms were pale staghorn, white-tipped _Acropora_ and brain coral next
to dead staghorn. Coral video has not been tested. Reproduce:

```sh
uv run --no-sync python scripts/bleaching/fetch.py /tmp/bleach
uv run --no-sync python scripts/bleaching/train.py /tmp/bleach          # evaluation only
uv run --no-sync python scripts/bleaching/train.py /tmp/bleach --write  # rewrite the probe
```

## Troubleshooting

| Symptom                                                | Fix                                                                                                          |
| ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------ |
| `health.mock` is `true` although ML deps are installed | Weights missing: `uv run reefchronicle-worker --list-models` and install the roles that show `not installed` |
| `model_unavailable` error on `job.start`               | A job requested an adapter explicitly (`params.detector`) whose weights are missing                          |
| `download … exceeded its declared size budget`         | The upstream repository grew; check the Hub page, then update `size_bytes` in the catalogue                  |
| `hardware_error` / `job.failed` with `retryable: true` | Accelerator OOM. Retry (the adapter is now on CPU) or set `REEFCHRONICLE_DEVICE=cpu`                         |
| Very slow tracking                                     | A larger SAM 2.1 tracker is installed (base-plus ≈ 1.5× tiny); lower `track_fps`, or close other GPU apps    |
| `HF_HUB_OFFLINE` errors when loading BioCLIP           | open_clip looks for `open_clip_config.json` in the snapshot; reinstall `bioclip`                             |
| Worker prints nothing on stdout                        | stdout is protocol-only; logs are on stderr (`REEFCHRONICLE_WORKER_LOG_LEVEL=DEBUG`)                         |

## Licenses and attribution

All catalogue models are Apache-2.0 or MIT. BioCLIP's weights are MIT-licensed; its training
data (TreeOfLife-10M) is a mix of CC licences and the model card asks for citation of
Stevens et al., _BioCLIP: A Vision Foundation Model for the Tree of Life_ (CVPR 2024). WoRMS
data is CC BY 4.0 ("WoRMS Editorial Board, World Register of Marine Species"). The real
fixture clips are CC BY 4.0, Dominique Pelletier / Ifremer (see `fixtures/real/ATTRIBUTION.md`).
