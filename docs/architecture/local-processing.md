# Local processing

Heavy video and AI processing runs **only on the diver's desktop**. It must work offline. It
never runs in the cloud, in Go or in the web app.

## Process model

```
Svelte UI ──(Tauri IPC)──► Rust host ──(spawn, NDJSON stdin/stdout)──► Python worker
                               │                                          │
                               └──(spawn)──► ffmpeg / ffprobe*            ├─ reads local video files
                                                                          └─ writes artifacts to workspace*
```

- **Svelte (apps/desktop/src):** presentation only. Displays local media through Tauri's
  `asset:` protocol (CSP allows `asset:`/`http://asset.localhost`) and receives small JSON
  results. **It never handles raw frames or video bytes.**
- **Rust host (apps/desktop/src-tauri):** owns process lifecycle, filesystem access, the local
  database (SQLite, planned), job orchestration and the sync client. It talks to the worker via
  [`src/worker.rs`](../../apps/desktop/src-tauri/src/worker.rs).
- **Python worker (services/ai-worker):** stateless request handler behind the
  [NDJSON protocol](../ai/worker-protocol.md). It loads models through adapter interfaces
  ([ai.md](ai.md)) and reads video directly from disk (FFmpeg/OpenCV/PyTorch later).

## Phase 0 implementation

- `worker_health` Tauri command → `worker::health()` spawns the worker, sends `health`, reads
  one response line (60 s timeout to allow first-run `uv` setup), sends `shutdown`, and waits
  or kills the process.
- Worker command: `REEFCHRONICLE_WORKER_CMD` (whitespace-separated, never run through a shell).
  Debug builds default to `uv run --quiet --project <repo>/services/ai-worker reefchronicle-worker`.
  Release builds require the variable until the worker ships as a bundled sidecar.
- The worker redirects file descriptor 1 to stderr at startup and writes protocol messages to a
  private duplicate. Stray prints from Python or native libraries therefore can't corrupt the
  stream.

## Rules

1. Large data (frames, masks, embeddings, clips) moves **by local file path**. The worker writes
   to a job workspace directory that the host provides, and returns paths.
2. stdout is protocol-only, and logs go to stderr. Every request gets exactly one terminal
   response (`result` or `error`). Progress `event` messages are reserved.
3. The protocol is versioned (`v`). Both sides reject versions they do not support.
4. Workers must not require network access for processing. Model weights are installed
   explicitly by the user (planned model manager) and are never downloaded by tests or CI.
5. Processing results always carry provenance (model family, exact checkpoint/version,
   parameters, source video and frame/timestamp) and start as `AI_UNVERIFIED`.

## Planned (not Phase 0)

- Long-lived worker with job IDs, progress events and cancellation.
- Worker packaging as a Tauri sidecar with a pinned, relocatable Python environment.
- Local workspace layout (`<library>/media`, `<library>/derived/<job-id>/...`) and SQLite schema.
- GPU/accelerator selection (CUDA, Apple MPS) behind the adapter layer.
