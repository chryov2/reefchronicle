# ReefChronicle development progress

Resume guide for any Claude Code session. Read this first, then `CLAUDE.md`,
`docs/product/requirements.md` (product brief), `docs/architecture/domain-model.md` and
`docs/ai/worker-protocol.md`.

Last updated: 2026-12-19 (session 1).

## Environment verified on this machine

- macOS, Apple M5 (arm64), 24 GB RAM, Xcode 27.3.
- Node 26.13.1, pnpm 12.21.0, Go 1.27.4, Rust 1.100, uv 0.13.8 (Python 3.13.5 managed by uv),
  FFmpeg/ffprobe 9.0.2, sqlite3 3.54.
- Docker Desktop 29.9.3 is installed at `/Applications/Docker.app`; the CLI is **not** on PATH
  by default: `export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"`.
- Network access is available (PyPI, Hugging Face, WoRMS, npm reachable).
- No PyTorch installed yet. No underwater footage on disk; fixtures are generated with FFmpeg.

## Phase status

| Phase | Scope                                                     | Status                                                      |
| ----- | --------------------------------------------------------- | ----------------------------------------------------------- |
| 0     | Repository foundation                                     | ✅ verified (all baseline suites pass; committed `7e21e77`) |
| 1     | SQLite, media library, ingestion, playback                | 🔄 in progress                                              |
| 2     | Camera metadata, dive log, telemetry (FIT/UDDF/CSV, GPMF) | ⏳ planned (telemetry crate delegated)                      |
| 3     | Worker lifecycle, jobs, adapters                          | ⏳ planned (worker delegated)                               |
| 4     | Real detection, segmentation, tracking                    | ⏳ planned                                                  |
| 5     | Interactive player and encounter timeline                 | ⏳ planned                                                  |
| 6     | Taxonomy and biological knowledge                         | ⏳ planned                                                  |
| 7     | Species passport                                          | ⏳ planned                                                  |
| 8     | Projects, sites, plots, persistent entities               | ⏳ planned                                                  |
| 9     | Cross-dive matching, longitudinal comparison              | ⏳ planned                                                  |
| 10    | Go backend, auth, PostGIS, object storage                 | ⏳ planned (delegated)                                      |
| 11    | Sync, privacy, permissions, provenance                    | ⏳ planned                                                  |
| 12    | Web application                                           | ⏳ planned                                                  |
| 13    | Mobile companion                                          | ⏳ planned                                                  |
| 14    | Integration, performance, accessibility, security         | ⏳ planned                                                  |
| 15    | Docs, demo dataset, scientific validation                 | ⏳ planned                                                  |

## Current phase: 1 (desktop foundation)

Work items:

- [ ] Rust: SQLite (rusqlite, bundled) with embedded migrations, app state, library root
- [ ] Rust: ffprobe metadata extraction, streaming SHA-256, duplicate detection
- [ ] Rust: thumbnail + filmstrip + 720p proxy generation as background jobs with progress events
- [ ] Rust: relink missing files, Tauri commands for dives/media
- [ ] Svelte: workstation shell (left/center/bottom/right panels), design tokens, light/dark
- [ ] Svelte: dive library, import flow, media detail, video player with proxy playback
- [ ] Tests: Rust unit tests with FFmpeg-generated fixtures, Vitest for client logic

## Architectural decisions (this session)

1. **SQLite lives in the Rust host** (`rusqlite`, bundled SQLite, WAL). The frontend never
   opens the database; it calls typed Tauri commands validated with zod on the way in.
2. **Library layout**: `<app_data>/reefchronicle.sqlite`, `<app_data>/derived/<asset_id>/`
   (`thumb.jpg`, `filmstrip.jpg`, `proxy.mp4`), `<app_data>/jobs/<job_id>/` (worker
   workspaces), `<app_data>/models/`. Override root with `REEFCHRONICLE_LIBRARY_DIR`.
3. **FFmpeg is an external binary** found on PATH (or `REEFCHRONICLE_FFMPEG`,
   `REEFCHRONICLE_FFPROBE`). Proxies: H.264 720p, VideoToolbox when available, software x264
   fallback; timestamps are preserved so proxy time == original time.
4. **Playback uses proxies** through Tauri's asset protocol; original paths are allowed into the
   asset scope dynamically at import/relink time.
5. **Worker protocol v1 extended additively** with jobs and events (see
   `docs/ai/worker-protocol.md`). The worker is long-lived and multi-threaded (control on the
   main thread, one job at a time on a worker thread).
6. **Model choices (Apple Silicon first, CUDA compatible)**: detector Grounding DINO tiny
   (transformers) with OWLv2 fallback; segmenter/tracker SAM 2.1 hiera tiny via transformers
   with an OpenCV box tracker fallback; embeddings DINOv2 small; taxonomy BioCLIP (open_clip)
   zero-shot over a curated marine taxon list with CLIP fallback. ML deps are an optional
   extra (`uv sync --extra ml`); CI runs mock adapters only.
7. **IDs are UUIDv7 strings** everywhere; readable entity codes are allocated by the creator and
   verified unique per project on sync (see domain model).
8. **Dev authentication**: the Go API embeds a development OIDC issuer (discovery, JWKS,
   PKCE code flow, fixed dev users) enabled only when `AUTH_MODE=dev`; it refuses to start in
   `APP_ENV=production`. Any standards-compliant issuer works in production.

## Test results

- 2026-12-19 baseline (Phase 0): `pnpm check` ✅, `pnpm test:js` ✅ (6 tests), `go test -race`
  ✅, `pytest` ✅ (14 tests), `cargo test` ✅.

## Known bugs

- None recorded yet.

## Blockers

- Google Drive import needs Google OAuth client credentials (not available). The integration
  boundary will be implemented and tested with a fake provider; setup documented.

## Exact next steps

1. Implement Phase 1 Rust modules (`db`, `library`, `ffmpeg`, `jobs`) and commands.
2. Build the desktop workstation shell and player.
3. Integrate the delegated telemetry crate (Phase 2) and worker job manager (Phase 3).
