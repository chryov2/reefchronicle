# 0002. Tauri 2 desktop with a Rust host and SvelteKit SPA

- Status: Accepted
- Date: 2026-11-16

## Context

The desktop app is the primary heavy-processing client. It needs local filesystem access,
process orchestration (Python worker, FFmpeg), a local database, offline operation, a small
footprint and a modern web UI shared in style with the web app.

## Decision

- **Tauri 2** with a **Rust host** (`apps/desktop/src-tauri`) and a **SvelteKit SPA** frontend
  (`apps/desktop`). It was scaffolded with the official `sv create` (SvelteKit 2) plus
  `tauri init`.
- SvelteKit uses `adapter-static` with `fallback: 'index.html'` and `ssr = false`, because
  Tauri has no Node server.
- The Rust host owns process lifecycle, filesystem, local SQLite (planned), job orchestration
  and sync. The Svelte layer is presentation only and **never receives raw frames or video
  bytes**. Local media is displayed through Tauri's `asset:` protocol by path.
- A strict CSP is configured in `tauri.conf.json`. App commands are explicit
  (`invoke_handler`), and plugins are added only when needed (currently only `tauri-plugin-log`
  in debug builds).
- Bundle identifier: `org.reefchronicle.desktop` (a placeholder until a domain is confirmed).

## Consequences

- Native performance for orchestration and a small binary compared to Electron.
- Rust is required to build the desktop app. CI installs WebKitGTK dependencies on Linux.
- `tauri::generate_context!` embeds the built frontend at compile time, so Rust checks need
  `apps/desktop/build` to exist (`infra/scripts/ensure-desktop-frontend.sh`).
- Packaging the Python worker as a sidecar is future work. Release builds currently need
  `REEFCHRONICLE_WORKER_CMD`.

## Alternatives considered

- **Electron:** larger footprint. Node in the main process tempts moving heavy work into JS.
- **Native per-OS UI:** triples UI effort.
- **create-tauri-app:** also official, but using `sv create` keeps web and desktop on one
  generator with identical lint/test setup.
