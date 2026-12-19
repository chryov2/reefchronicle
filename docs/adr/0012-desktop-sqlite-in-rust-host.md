# 0012. Desktop data lives in SQLite owned by the Rust host

- Status: Accepted
- Date: 2026-12-19

## Context

The desktop must work offline, survive restarts mid-job, and never pass frames or file bytes
through the webview. Several processes touch the same data: the UI, background jobs (hashing,
proxies, AI jobs) and the sync client.

## Decision

- One SQLite database (`rusqlite`, bundled, WAL) per library, opened only by the Rust host.
  The Svelte UI calls typed Tauri commands and receives small JSON.
- Library layout: `<root>/reefchronicle.sqlite`, `derived/<asset>/` (thumbnail, filmstrip,
  proxy), `jobs/<job>/` (worker workspaces and checkpoints), `models/`, `telemetry/`,
  `validation/`, `downloads/google-drive/`. `<root>` is `REEFCHRONICLE_LIBRARY_DIR` or the
  platform app-data directory. Original videos are referenced in place, never copied.
- Embedded, append-only SQL migrations (`src/db/migrations/NNNN_*.sql`).
- Background work goes through a persistent job manager: jobs are rows, progress is pushed to the
  UI as events, and unfinished jobs are re-queued at startup. AI jobs reuse the host job id as
  the worker job id so a retried job resumes from the worker's checkpoint.
- Field names match the domain model and the API (`snake_case`), so sync payloads map 1:1.

## Consequences

- The UI cannot corrupt data or read arbitrary files; asset-protocol access is granted per file.
- A single writer lock serializes database access; long work runs outside the lock.
- Schema changes need a migration on both the desktop and the API.

## Alternatives considered

- SQLite from the webview (tauri-plugin-sql): exposes SQL to UI code and splits ownership.
- An embedded server database: heavier and unnecessary for one user per library.
