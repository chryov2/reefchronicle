# reefchronicle-worker

The local AI worker. It runs **only on the desktop machine**, is spawned by the Tauri host,
and talks over versioned newline-delimited JSON on stdin and stdout
([protocol spec](../../docs/ai/worker-protocol.md)). It is long-lived: control requests are
answered immediately on the protocol thread while one job at a time runs on a worker thread
and reports progress through events.

```sh
uv sync                                  # base deps (numpy, OpenCV, Pillow) + dev tools
uv run pytest                            # 52 tests, mock adapters only, no downloads
uv run ruff check . && uv run ruff format --check .
echo '{"v":1,"id":"1","method":"health"}' | uv run reefchronicle-worker

uv sync --extra ml                       # torch, transformers, open_clip (real adapters)
uv run reefchronicle-worker --list-models
uv run reefchronicle-worker --install owlv2-base sam2.1-hiera-tiny dinov2-small bioclip-2
REEFCHRONICLE_ML_TESTS=1 uv run pytest -m ml   # real-model tests (needs fixtures/real)
uv run python scripts/ml_smoke.py        # time every real adapter on this machine
```

Model sources, licences and hardware notes: [docs/ai/models.md](../../docs/ai/models.md).

## Layout

| Path                              | What                                                                                   |
| --------------------------------- | -------------------------------------------------------------------------------------- |
| `protocol.py`                     | Message parsing/encoding, error codes, param validation                               |
| `server.py`                       | Main loop, control handlers, CLI (`--install`, `--list-models`)                       |
| `jobs/manager.py`                 | Job queue, runner thread, `JobContext` (progress, checkpoints, cancellation)           |
| `jobs/analyze.py`                 | `analyze_video`: detect → group encounters → track → describe → `analysis.json`       |
| `jobs/tools.py`                   | `segment_point`, `track_object`, `classify_track`, `embed_track`, `match_candidates`, `model_install` |
| `adapters/base.py`                | `Detector`, `Segmenter`, `Tracker`, `TaxonomyClassifier`, `EmbeddingExtractor`, `ReIdentifier` |
| `adapters/registry.py`            | Adapter selection (`auto` → first real adapter with weights, else mock); env overrides  |
| `adapters/mock.py`                | Deterministic colour-blob mocks for synthetic fixtures (always `"mock": true`)          |
| `adapters/{owlv2,grounding_dino}` | Open-vocabulary detectors                                                              |
| `adapters/sam2.py`                | SAM 2.1 image segmenter and chunked streaming video tracker                            |
| `adapters/opencv_tracker.py`      | Optical-flow box tracker (no weights)                                                  |
| `adapters/dinov2.py`              | Visual embeddings                                                                      |
| `scripts/coral_eval`                 | Labelled Commons coral photos; compares taxonomy classifiers (docs/ai/models.md)      |
| `adapters/{bioclip,clip_classifier}` | Zero-shot taxonomy (BioCLIP, BioCLIP 2, CLIP)                                       |
| `adapters/reid.py`                | Rule-based re-identification scorer (appearance / location / combined)                |
| `taxonomy.py`, `data/marine_taxa.json` | Candidate taxa (WoRMS-resolved) and per-rank confidence aggregation              |
| `video.py`, `geometry.py`         | Presentation-time frame sampling; RLE/polygon/box/shape utilities                       |
| `hardware.py`, `models.py`        | Device selection (CUDA > MPS > CPU), model catalogue and bounded installation          |

## Rules

- stdout carries protocol messages only. Logs go to stderr. The worker redirects fd 1 to
  stderr at startup so native libraries can't corrupt the stream.
- Frames, masks, embeddings and clips are passed **by local file path**, never inline.
- Domain code depends on adapter interfaces only
  ([docs/architecture/ai.md](../../docs/architecture/ai.md)); never couple to a model.
- Every artifact carries provenance (`family`, `checkpoint`, `version`, `params`, `device`,
  `mock`) and starts as `AI_UNVERIFIED`. Confidences are uncalibrated (`calibrated: false`).
- Weights are installed explicitly and never downloaded by tests or CI. Mock results are
  demonstration data and are labelled `"mock": true`.

## Environment variables

| Variable                                   | Default                                   | Purpose                                   |
| ------------------------------------------ | ----------------------------------------- | ----------------------------------------- |
| `REEFCHRONICLE_MODELS_DIR`                 | per-user app data dir (see models.md)     | Weights location; also sets `HF_HOME`     |
| `REEFCHRONICLE_DEVICE`                     | auto                                      | `cuda`, `mps` or `cpu`                    |
| `REEFCHRONICLE_ADAPTER_<ROLE>`             | `auto`                                    | Pin an adapter id per role                |
| `REEFCHRONICLE_WORKER_LOG_LEVEL`           | `INFO`                                    | stderr log level                          |
| `REEFCHRONICLE_FFPROBE` / `_FFMPEG`        | `ffprobe` / `ffmpeg`                      | Binaries used for duration probing/fixtures |
| `REEFCHRONICLE_ML_TESTS`                   | unset                                     | `1` enables `@pytest.mark.ml` tests       |
