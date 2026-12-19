# reefchronicle-worker

The local AI worker. It runs **only on the desktop machine**, is spawned by the Tauri host,
and talks over versioned newline-delimited JSON on stdin and stdout
([protocol spec](../../docs/ai/worker-protocol.md)).

Phase 0 is a mock: it answers `health` and `shutdown` only. It has no models, no video
processing and no runtime dependencies.

```sh
uv sync                                  # create .venv with dev tools
uv run pytest                            # tests
uv run ruff check . && uv run ruff format --check .
echo '{"v":1,"id":"1","method":"health"}' | uv run reefchronicle-worker
```

Rules:

- stdout carries protocol messages only. Logs go to stderr. The worker redirects fd 1 to
  stderr at startup so native libraries can't corrupt the stream.
- Frames, masks, embeddings and clips are passed **by local file path**, never inline.
- Model families are reached through adapter interfaces
  ([docs/architecture/ai.md](../../docs/architecture/ai.md)). Never hard-code a specific
  model into domain logic.
- Never download model weights in tests or CI.
