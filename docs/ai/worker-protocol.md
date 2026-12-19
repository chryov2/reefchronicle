# Local AI worker protocol, v1

The desktop host (Rust) talks to the local AI worker (Python) over **newline-delimited JSON
(NDJSON)** on the worker's stdin/stdout.

- Implementations: [`services/ai-worker/src/reefchronicle_worker/protocol.py`](../../services/ai-worker/src/reefchronicle_worker/protocol.py),
  [`apps/desktop/src-tauri/src/worker.rs`](../../apps/desktop/src-tauri/src/worker.rs)
- TS types: `WorkerHealth`, `WORKER_PROTOCOL_VERSION` in `@reefchronicle/shared-types`

## Transport

- One UTF-8 JSON object per line, terminated by `\n`. JSON serialization never emits raw
  newlines inside a message.
- **stdin:** requests from host to worker.
- **stdout:** responses (and future events) from worker to host. **Nothing else, ever.**
- **stderr:** human-readable logs. The host may forward or capture them.
- **Binary data never travels over stdout.** Frames, masks, embeddings and clips are written to
  files in a workspace directory provided by the host and referenced by absolute local path.

## Messages

Request (host → worker):

```json
{ "v": 1, "id": "health", "method": "health", "params": {} }
```

| Field    | Type             | Notes                                         |
| -------- | ---------------- | --------------------------------------------- |
| `v`      | integer          | Protocol version. Must equal `1`.             |
| `id`     | non-empty string | Chosen by the host and echoed in the response |
| `method` | non-empty string | See methods below                             |
| `params` | object           | Optional, defaults to `{}`                    |

Result (worker → host):

```json
{ "v": 1, "id": "health", "type": "result", "result": { ... } }
```

Error (worker → host):

```json
{ "v": 1, "id": "x", "type": "error", "error": { "code": "unknown_method", "message": "..." } }
```

`id` is `null` only when the request could not be parsed far enough to read it.

| Error code            | Meaning                                                            |
| --------------------- | ------------------------------------------------------------------ |
| `invalid_request`     | Not JSON, not an object, or missing/invalid `id`/`method`/`params` |
| `unsupported_version` | `v` is not a version this worker supports                          |
| `unknown_method`      | Method not implemented                                             |
| `internal_error`      | Handler failed. Details are logged to stderr, not leaked           |

Reserved for later: `"type": "event"` messages (progress, partial results) correlated by `id`,
always followed by exactly one terminal `result` or `error`.

## Semantics

- Every request receives **exactly one** terminal response.
- Blank lines are ignored. After an error, the worker keeps serving.
- On EOF of stdin the worker exits with status 0.
- The host rejects responses whose `v` it does not support.

## Methods (v1)

### `health`

Result:

```json
{
  "status": "ok",
  "worker_version": "0.1.0",
  "protocol_version": 1,
  "python_version": "3.13.5",
  "mock": true
}
```

`mock` is `true` while no real model adapters are installed (Phase 0).

### `shutdown`

Result `{ "status": "shutting_down" }`. The worker then exits with status 0 and ignores any
further input.

## Versioning

- Additive changes (new methods, new optional fields) keep `v: 1`. Receivers ignore unknown
  fields.
- Breaking changes increment `v`. The host may support several versions during transitions.

## Try it

```sh
pnpm worker:health
# or
printf '%s\n' '{"v":1,"id":"1","method":"health"}' | uv run --directory services/ai-worker reefchronicle-worker
```
