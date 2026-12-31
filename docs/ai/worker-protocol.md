# Local AI worker protocol, v1

The desktop host (Rust) talks to the local AI worker (Python) over **newline-delimited JSON
(NDJSON)** on the worker's stdin/stdout. The worker is a **long-lived process**: the host
starts it once per session, sends many requests, and shuts it down on exit.

- Implementations: [`services/ai-worker/src/reefchronicle_worker/protocol.py`](../../services/ai-worker/src/reefchronicle_worker/protocol.py),
  [`apps/desktop/src-tauri/src/worker.rs`](../../apps/desktop/src-tauri/src/worker.rs)
- TS types: `WorkerHealth`, `WORKER_PROTOCOL_VERSION` in `@reefchronicle/shared-types`

## Transport

- One UTF-8 JSON object per line, terminated by `\n`. JSON serialization never emits raw
  newlines inside a message.
- **stdin:** requests from host to worker.
- **stdout:** responses and events from worker to host. **Nothing else, ever.**
- **stderr:** human-readable logs. The host may forward or capture them.
- **Binary data never travels over stdout.** Frames, masks, embeddings and clips are written to
  files in a workspace directory provided by the host and referenced by absolute local path.

## Messages

Request (host → worker):

```json
{ "v": 1, "id": "r-42", "method": "job.start", "params": {} }
```

| Field    | Type             | Notes                                         |
| -------- | ---------------- | --------------------------------------------- |
| `v`      | integer          | Protocol version. Must equal `1`.             |
| `id`     | non-empty string | Chosen by the host and echoed in the response |
| `method` | non-empty string | See methods below                             |
| `params` | object           | Optional, defaults to `{}`                    |

Result (worker → host): `{ "v": 1, "id": "r-42", "type": "result", "result": { ... } }`

Error (worker → host):
`{ "v": 1, "id": "r-42", "type": "error", "error": { "code": "unknown_method", "message": "...", "details": {} } }`

Event (worker → host, zero or more per job, **not** correlated with a request id but with a
`job_id`):

```json
{ "v": 1, "type": "event", "event": "job.progress", "job_id": "j-1", "data": { ... } }
```

`id` is `null` in an error only when the request could not be parsed far enough to read it.

| Error code            | Meaning                                                            |
| --------------------- | ------------------------------------------------------------------ |
| `invalid_request`     | Not JSON, not an object, or missing/invalid `id`/`method`/`params` |
| `invalid_params`      | Params failed validation; `details` names the field                |
| `unsupported_version` | `v` is not a version this worker supports                          |
| `unknown_method`      | Method not implemented                                             |
| `unknown_job`         | No such `job_id`                                                   |
| `job_busy`            | A job of an exclusive class is already running                     |
| `model_unavailable`   | The requested adapter's weights are not installed                  |
| `hardware_error`      | Accelerator failure (OOM, driver). The job may be retried on CPU   |
| `internal_error`      | Handler failed. Details are logged to stderr, not leaked           |

## Semantics

- Every request receives **exactly one** terminal response (`result` or `error`), promptly.
  Long-running work is a **job**: `job.start` returns immediately with a `job_id`, progress is
  reported through events, and completion is an event too (`job.finished`, `job.failed`,
  `job.cancelled`).
- Control methods (`health`, `job.cancel`, `job.status`, …) are answered while a job is
  running; the worker services stdin on its main thread and runs jobs on a worker thread.
- Blank lines are ignored. After an error, the worker keeps serving.
- On EOF of stdin, the worker cancels running jobs, flushes checkpoints and exits with status 0.
- The host rejects messages whose `v` it does not support.

## Methods

### `health`

```json
{
  "status": "ok",
  "worker_version": "0.2.0",
  "protocol_version": 1,
  "python_version": "3.13.5",
  "mock": false,
  "ml_installed": true,
  "capabilities": ["jobs", "events", "hardware", "models", "adapters", "resume", "cancel"],
  "device": "mps",
  "models_dir": "/Users/me/Library/Application Support/org.reefchronicle.desktop/models",
  "job_kinds": [
    "analyze_video",
    "classify_track",
    "embed_track",
    "match_candidates",
    "model_install",
    "segment_point",
    "track_object"
  ]
}
```

`mock` is `true` whenever a core role (detector, segmenter, classifier, embedder) would run
with a mock adapter, either because ML dependencies are missing (`ml_installed: false`) or
because weights are not installed. Mock results are **demonstration data** and every artifact
they produce carries `"mock": true`.

### `shutdown`

Result `{ "status": "shutting_down" }`. Running jobs are cancelled and checkpointed. The worker
then exits with status 0 and ignores further input.

### `hardware.info`

```json
{
  "device": "mps",
  "device_name": "Apple M-series GPU",
  "available": { "cuda": false, "mps": true, "cpu": true },
  "torch_version": "2.16.0",
  "torch_installed": true,
  "cpu_count": 10,
  "memory_total_bytes": 25769803776
}
```

### `models.list`

Returns the model catalogue: `[{ "id", "role", "family", "checkpoint", "version", "license",
"source_url", "size_bytes", "installed": bool, "path" }]`. Roles are `detector`, `segmenter`,
`tracker`, `taxonomy_classifier`, `embedding_extractor`, `reidentifier`, `condition_assessor`.

### `models.install`

Params `{ "model_id", "job_id"?, "workspace_dir"? }`. Starts a job of kind `model_install`
(result `{ "job_id", "status": "queued" }`; progress and completion arrive as job events) that
downloads the documented checkpoint into the models directory (`REEFCHRONICLE_MODELS_DIR`).
Downloads are bounded by the catalogue's declared `size_bytes` and never happen implicitly.
The same installation is available from a shell: `reefchronicle-worker --install <model_id>…`
and `reefchronicle-worker --list-models`.

### `adapters.list`

Returns the configured adapter per role: `{ "detector": { "id", "mock": bool, "ready": bool,
"reason" }, ... }`.

### `job.start`

Params:

```json
{
  "kind": "analyze_video",
  "job_id": "01J...",
  "workspace_dir": "/abs/path/derived/<asset>/<job>",
  "params": { ... },
  "resume": false
}
```

`job_id` is chosen by the host (UUIDv7) so that a job can be identified across worker
restarts. `workspace_dir` must exist; the worker writes checkpoints and artifacts there. With
`resume: true` the worker continues from the last checkpoint in the workspace if one exists.

Result `{ "job_id", "status": "queued", "queue_position" }`. Jobs run one at a time in
submission order; `job_busy` is returned when the same `job_id` is already queued or running,
or when the queue is full.

Job kinds and their `params`:

| Kind               | Params                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 | Artifacts (in workspace)                                                                                                                                                                                 |
| ------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `analyze_video`    | `video_path`, `categories[]`, `sample_fps` (default 1), `start_s`, `end_s`, `max_tracks` (20), `max_side` (720), `detection_threshold` (0.3), `nms_iou` (0.7), `min_encounter_detections` (2), `max_gap_s` (3), `track_pad_s` (1), `max_track_duration_s` (90), `track_fps` (5), `reef_track_fps` (2), `track_max_side` (480), `chunk_frames` (48), `representative_frames` (5), `anchor_iou` (0.5), `max_reseeds` (4), adapter ids `detector`, `segmenter`, `tracker`, `classifier`, `embedder`, `condition_assessor` | `detections.jsonl`, `encounters.json`, `tracks/<track_id>.json`, `tracks/<track_id>.thumb.jpg`, `tracks/<track_id>.identification.json`, `embeddings/<track_id>.npy`, `analysis.json`, `checkpoint.json` |
| `segment_point`    | `video_path`, `t_s`, `point: [x, y]` (normalized) and/or `box`, `max_side`, `segmenter`                                                                                                                                                                                                                                                                                                                                                                                                                                | `segment.json` (box, polygon, RLE, score, shape descriptor, provenance)                                                                                                                                  |
| `track_object`     | `video_path`, `seed: { t_s, box or point or rle, category }`, `start_s`, `end_s`, `direction` (`forward`, `backward`, `both`), `track_fps`, `max_side`, `chunk_frames`, `track_id`, `origin` (`MANUAL`), `tracker`, `segmenter`                                                                                                                                                                                                                                                                                        | `tracks/<track_id>.json`, `tracks/<track_id>.thumb.jpg`                                                                                                                                                  |
| `classify_track`   | `video_path`, `track_path`, `max_frames` (5), `category`, `classifier`                                                                                                                                                                                                                                                                                                                                                                                                                                                 | `identification.json`                                                                                                                                                                                    |
| `embed_track`      | `video_path`, `track_path`, `max_frames` (5), `embedder`                                                                                                                                                                                                                                                                                                                                                                                                                                                               | `embeddings/<track_id>.npy`, `shape.json`                                                                                                                                                                |
| `match_candidates` | `query: { embedding_path or embedding[], shape, taxon, plot_id, depth_m, landmarks[] }`, `candidates: [{ entity_id, code, embedding_paths[] or embeddings[], shape, taxon, plot_id, depth_m, landmarks[] }]`, `method` (`APPEARANCE_ONLY`, `LOCATION_ONLY`, `COMBINED`)                                                                                                                                                                                                                                                | `matches.json` (ranked, component scores, `status: UNVERIFIED`)                                                                                                                                          |
| `model_install`    | `model_id`                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                             | files under the models dir, `install.json`                                                                                                                                                               |

### `job.status`

Params `{ "job_id" }`. Result `{ "job_id", "status", "stage", "progress", "message",
"started_at", "finished_at", "error", "result" }`.

### `job.cancel`

Params `{ "job_id" }`. Result `{ "job_id", "status": "cancelling" }`. The job writes a
checkpoint, then emits `job.cancelled`.

### `job.list`

Result `{ "jobs": [ status objects ] }` for jobs known to this worker process.

## Events

| Event            | `data`                                                                                   |
| ---------------- | ---------------------------------------------------------------------------------------- |
| `job.started`    | `{ "kind", "stage" }`                                                                    |
| `job.progress`   | `{ "stage", "progress": 0.0–1.0, "message", "eta_s", "items_done", "items_total" }`      |
| `job.checkpoint` | `{ "stage", "checkpoint_path" }`                                                         |
| `job.partial`    | `{ "stage", "artifact": "...", "path" }` (e.g. one track finished, UI may load it early) |
| `job.finished`   | `{ "result": { ... }, "duration_s" }`                                                    |
| `job.failed`     | `{ "error": { "code", "message", "details", "retryable": bool } }`                       |
| `job.cancelled`  | `{ "stage", "checkpoint_path" }`                                                         |
| `worker.log`     | `{ "level", "message" }` (optional mirror of important stderr lines)                     |

## Artifact formats

- **Timestamps** are presentation times in seconds (`t_s`) from the video's own timeline.
  Frame indices are informational; never assume constant frame rate.
- **Boxes** are `[x, y, w, h]` normalized to `[0, 1]` of the frame.
- **Polygons** are lists of `[x, y]` normalized points (simplified, ≤ 64 points by default).
- **Masks** are COCO-style uncompressed RLE at the analysis resolution:
  `{ "size": [h, w], "counts": [..] }`. Polygons are derived from masks for cheap overlay
  drawing; RLE is kept for shape descriptors and export.
- **Track file** (`tracks/<id>.json`):

```json
{
  "track_id": "01J...",
  "category": "turtle",
  "origin": "AUTO",
  "start_s": 512.3,
  "end_s": 540.1,
  "confidence": 0.71,
  "tracking_quality": "GOOD",
  "frames": [{ "t_s": 512.3, "frame_index": 15369, "bbox": [0.1, 0.2, 0.3, 0.3], "polygon": [[...]], "rle": { ... }, "score": 0.9, "visible": true }],
  "provenance": { "detector": { "family": "...", "checkpoint": "...", "version": "..." }, "segmenter": {...}, "tracker": {...}, "device": "mps", "mock": false }
}
```

`analyze_video` tracks also carry `detector_checks` (`[{ "t_s", "iou" }]`, one per
detection of the encounter; `other_animal: true` when the outline instead matches another
detection of the category at that moment), `detector_agreement` (share of checks with IoU ≥
`anchor_iou` or `other_animal`; below 0.6 a `GOOD` track becomes `UNCERTAIN`) and `reseeds`.
Frames in a stretch that failed its check, and frames an earlier track of the same category
already outlines (box IoU ≥ 0.7), are `visible: false`. Polygons are traced from a lightly blurred mask and smoothed
along the contour; clients resample them to a common point count to blend between keyframes.

- **Identification file**: `{ "ranks": { "kingdom": {"name", "confidence"}, ..., "species": {...} },
"display_name": "Acropora sp.", "display_rank": "genus", "alternatives": [...],
"frames_used": [...], "provenance": {...}, "calibrated": false }`.
- **Condition suggestion** (`analysis.json` encounter field `condition`, `null` unless a
  `condition_assessor` applies to the category, which is hard corals only): `{ "flags":
{ "possible_bleaching": { "score": 0.0–1.0, "flag": bool, "threshold": 0.5 } },
"frames_used": [...], "calibrated": false, "probe_version", "crop_count", "provenance":
{ "condition_assessor": {...} }, "mock": bool, "verification_state": "AI_UNVERIFIED" }`. A real
  run never uses the mock assessor; without BioCLIP 2 it leaves `condition` null and adds a note.
- **Matches file**: `{ "method": "COMBINED", "candidates": [{ "entity_id", "rank",
"overall_score": 82, "components": { "visual": 0.89, "shape": 0.76, "taxonomy": 0.95,
"plot": 1.0, "depth": 0.84, "landmark": null } }], "provenance": {...} }`.

## Versioning

- Additive changes (new methods, new optional fields, new events) keep `v: 1`. Receivers ignore
  unknown fields.
- Breaking changes increment `v`. The host may support several versions during transitions.

## Try it

```sh
pnpm worker:health
# or
printf '%s\n' '{"v":1,"id":"1","method":"health"}' | uv run --directory services/ai-worker reefchronicle-worker
```
