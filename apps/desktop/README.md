# @reefchronicle/desktop

The primary ReefChronicle app: Tauri 2 with a Rust host (`src-tauri/`) and a Svelte 5 +
SvelteKit 2 SPA frontend (`adapter-static`, `ssr = false`).

- The Svelte UI is presentation only. It never receives raw frames or video bytes.
- The Rust host orchestrates local processes. `src-tauri/src/worker.rs` implements the
  [worker protocol](../../docs/ai/worker-protocol.md), exposed as the `worker_health` command.

```sh
pnpm dev:desktop                                  # from the repo root
pnpm --filter @reefchronicle/desktop check | lint | test | build
pnpm build:desktop-app                            # full bundle for this OS
cargo test --manifest-path src-tauri/Cargo.toml   # add `-- --ignored` for the worker round-trip
```

Worker command: `REEFCHRONICLE_WORKER_CMD` (whitespace-separated). Debug builds default to
`uv run` against `services/ai-worker`.
