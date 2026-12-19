# ReefChronicle development progress

Resume guide for any Claude Code session. Read this first, then `CLAUDE.md`,
`docs/product/requirements.md` (product brief), `docs/architecture/domain-model.md`,
`docs/architecture/telemetry.md` and `docs/ai/worker-protocol.md`.

Last updated: 2026-12-19 (session 1, stopped at the usage limit mid-Phase 2).

## Environment verified on this machine

- macOS, Apple M5 (arm64), 24 GB RAM, Xcode 27.3.
- Node 26.13.1, pnpm 12.21.0, Go 1.27.4, Rust 1.100, uv 0.13.8 (Python 3.13.5 managed by uv),
  FFmpeg/ffprobe 9.0.2, sqlite3 3.54.
- Docker Desktop 29.9.3 is installed; the CLI is **not** on PATH by default:
  `export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"`. It was running.
- Network access is available (PyPI, Hugging Face, WoRMS, npm reachable).
- No underwater footage on disk; synthetic fixtures are generated with FFmpeg
  (`apps/desktop/src-tauri/src/media/ffmpeg.rs` → `testutil::synth_video`).

## Phase status

| Phase | Scope                                                     | Status                                                                                       |
| ----- | --------------------------------------------------------- | -------------------------------------------------------------------------------------------- |
| 0     | Repository foundation                                     | ✅ verified, commit `7e21e77`                                                                |
| 1     | SQLite, media library, ingestion, playback                | ✅ done, commit `4deb9ee` (Rust 31 tests, UI built; see "Verification gaps")                 |
| 2     | Camera metadata, dive log, telemetry                      | 🔄 backend done (crate + host wiring + 3 tests); UI components written but **not yet wired** |
| 3     | Worker lifecycle, jobs, adapters                          | 🔄 delegated to a subagent (services/ai-worker), **uncommitted work in progress on disk**    |
| 4     | Real detection, segmentation, tracking                    | 🔄 same subagent (was verifying real inference on MPS when the session stopped)              |
| 5     | Interactive player and encounter timeline                 | ⏳ player + filmstrip timeline exist; overlays/encounters pending                            |
| 6     | Taxonomy and biological knowledge                         | ⏳ classifier adapters in the worker subagent's scope; WoRMS/OBIS providers in Go agent scope |
| 7     | Species passport                                          | ⏳                                                                                           |
| 8     | Projects, sites, plots, persistent entities               | ⏳ server entities in Go agent scope; desktop side pending                                   |
| 9     | Cross-dive matching, longitudinal comparison              | ⏳ ReIdentifier in worker scope; UI pending                                                  |
| 10    | Go backend, auth, PostGIS, object storage                 | 🔄 delegated to a subagent (services/api), **uncommitted work in progress on disk**          |
| 11    | Sync, privacy, permissions, provenance                    | ⏳ server side in Go agent scope; desktop sync client pending                                |
| 12    | Web application                                           | ⏳                                                                                           |
| 13    | Mobile companion                                          | ⏳                                                                                           |
| 14    | Integration, performance, accessibility, security         | ⏳                                                                                           |
| 15    | Docs, demo dataset, scientific validation                 | ⏳                                                                                           |

## What exists and works (verified by running it)

- **Rust host** (`apps/desktop/src-tauri`): `cargo test` 34 passed, clippy clean.
  - `db/`: rusqlite + WAL, migrations `0001_init`, `0002_telemetry`; repos for dives (patch with
    per-field provenance), media, jobs, provenance events, settings, telemetry streams and
    media↔telemetry alignments.
  - `media/`: ffprobe summary (GoPro firmware → model, Apple tags, rotation, ISO 6709 GPS,
    GPMF detection), streaming SHA-256 with cancel, thumbnails, 48-frame filmstrip, 720p proxy
    (`h264_videotoolbox` → `libx264` fallback) with progress and cancellation.
  - `jobs/`: persistent job manager (2 concurrent), `job:update`/`media:update` events, cancel,
    retry, resume on startup; `media_ingest` = hash → duplicate check → thumb/filmstrip →
    GPMF extraction → proxy. Ingest test with a duplicate copy passes.
  - `telemetry.rs`: import FIT/UDDF/CSV, extract GPMF from videos, fill empty dive fields with
    provenance (`DIVE_COMPUTER_FIT`, `CSV`, `GPMF`, …), clock-based auto alignment per video,
    manual offsets, video-time profiles.
  - `crates/dive-telemetry`: 45 tests (FIT, UDDF, CSV, GPMF parsers, alignment, summaries).
  - Commands registered in `lib.rs` (library, dives, media, jobs, telemetry, worker_health).
- **Desktop UI** (`apps/desktop/src`): svelte-check and eslint clean, `vite build` succeeds.
  Routes: `/dives`, `/dives/[id]` (dive log form with provenance labels, footage grid, import
  dialog), `/media`, `/media/[id]` (workstation: frame-accurate player, filmstrip timeline,
  inspector with relink/reprocess/remove/sharing/history), `/jobs`, `/settings`.
  Tokens in `src/lib/styles/tokens.css` (light/dark). `tauri dev` launched successfully with
  `REEFCHRONICLE_LIBRARY_DIR` pointing at a scratch dir (migrations applied, window opened).
- **Shared types** (`packages/shared-types`): domain records, telemetry types, `sampleAt`,
  formatters.

## Verification gaps (be honest about these)

- The UI was only launched, not clicked through: no import/playback run was observed in the
  real window yet. Backend paths are covered by Rust tests. Add Playwright (Phase 14) with a
  mocked `invoke` layer.
- Synthetic test videos were generated at `scratchpad/videos/` (GX010001.MP4, a byte-identical
  copy, clip2.mov) but not yet imported through the app.
- No real GoPro file was available, so GPMF extraction from MP4 is only tested on the negative
  path; the KLV parser itself is fixture-tested.

## Exact next steps (resume here)

1. **Wire the written telemetry components** (both compile, neither is mounted yet):
   - `apps/desktop/src/routes/dives/[id]/+page.svelte`: add
     `<TelemetryPanel diveId={id} {media} />` between the Footage and Dive log panels
     (`import TelemetryPanel from '$lib/components/TelemetryPanel.svelte'`).
   - `apps/desktop/src/routes/media/[id]/+page.svelte`: load `mediaTelemetry(id)` in the
     `$effect`, keep `profiles` in state, render `<DepthProfile {profiles} duration={…}
     {currentTime} onseek={(t) => player?.seek(t)} onoffset={async (s, o) => {
     await setTelemetryAlignment(id, s, o); profiles = await mediaTelemetry(id); }}
     onsuggest={(s) => suggestTelemetryAlignment(id, s)} />` under the `<Timeline>`, replacing
     the placeholder text; show depth/temp in the player status chip.
2. Run `pnpm check && pnpm --filter @reefchronicle/desktop lint && cargo test
   --manifest-path apps/desktop/src-tauri/Cargo.toml`, commit Phase 2, update this file.
3. **Collect subagent output.** Two forks were still running when the session stopped:
   - Python worker (`services/ai-worker/**`, `docs/ai/models.md`): protocol v1 jobs/events,
     adapters (mock + Grounding DINO/OWLv2, SAM 2.1, DINOv2, BioCLIP/CLIP, ReIdentifier),
     `uv sync --extra ml`, real-inference verification on MPS. Check `git status
     services/ai-worker`, run `uv run --directory services/ai-worker pytest` and `ruff check`,
     read its README, then commit.
   - Go backend (`services/api/**`, `infra/docker`, `packages/api-client/src/schema.d.ts`,
     `docs/api`, `docs/adr/0011-dev-oidc-issuer.md`, `.env.example` additions): migrations,
     modules, dev OIDC issuer, authz, sync, S3 pre-signed URLs, seed, tests. Check `git status
     services/api`, run `go -C services/api test -race ./...` (integration tests need
     `TEST_DATABASE_URL`, infra via `pnpm dev:infra`), `pnpm generate:api`, then commit.
   Neither agent runs git; anything they produced is uncommitted on disk.
4. Phase 3 host side: replace `worker.rs` one-shot health with a long-lived `WorkerManager`
   (spawn once, request/response map, forward `job.*` events to `JobManager` records, job
   workspaces under `<library>/jobs/<job_id>`), plus commands `analyze_media`,
   `hardware_info`, `models_list/install`, `adapters_list`.
5. Phases 4–5 UI: migration `0003_analysis` (analysis_runs, video_tracks, encounters,
   taxonomic_identifications, taxa, biological_facts), load `tracks/<id>.json` via a command,
   overlay snippet in `VideoPlayer` (outline / fill / spotlight / bbox / none; polygons are
   normalized so multiply by the rendered rect), encounter markers in `Timeline`, encounter
   list with thumbnails, click-to-segment via `segment_point`, identification panel with
   per-rank confidence and correction UI (append-only identifications + reviews).
6. Then Phases 6–9 (taxonomy cache + WoRMS/OBIS through the API with desktop cache, passport,
   projects/sites/plots/entities, matching + longitudinal view), 10–11 (desktop sync client
   with outbox/idempotency/conflicts, PKCE loopback login), 12 web (Tailwind + daisyUI), 13
   mobile, 14 QA, 15 docs/demo/validation module.

## Architectural decisions (this session)

1. SQLite lives in the Rust host (rusqlite, bundled, WAL). The frontend only calls commands.
2. Library layout: `<root>/reefchronicle.sqlite`, `derived/<asset>/{thumb,filmstrip,proxy}`,
   `jobs/<job>/`, `models/`, `telemetry/<stream>.json`; root = `REEFCHRONICLE_LIBRARY_DIR` or
   the app-data dir. Originals are never copied.
3. FFmpeg is an external binary (PATH, Homebrew dirs, or `REEFCHRONICLE_FFMPEG`/`FFPROBE`).
   Proxies preserve timestamps so proxy time == original time; the worker should analyze the
   proxy when present.
4. Playback via Tauri asset protocol; originals are added to the scope dynamically.
5. Worker protocol v1 extended additively with jobs and events (long-lived worker).
6. Model choices (Apple Silicon first): Grounding DINO tiny / OWLv2, SAM 2.1 hiera tiny via
   transformers, DINOv2 small, BioCLIP via open_clip, CLIP fallback. ML deps are an optional
   extra; CI runs mock adapters only.
7. UUIDv7 ids everywhere; readable entity codes allocated by the creator, verified per
   project on sync.
8. Dev auth: embedded dev OIDC issuer in the Go API behind `AUTH_MODE=dev`, refused in
   production (ADR-0011, written by the Go agent).
9. Telemetry: `telemetry_t = video_t + offset_s`; camera streams (GPMF) use offset 0, method
   `CAMERA`; dive-computer streams get `AUTO_CLOCK` from `recorded_at` vs `started_at`, user
   edits become `MANUAL`. Dive-log fields are filled only when empty unless the user chooses
   "Overwrite log"; `water_temp_c` = minimum (bottom) temperature.
10. ESLint rule `svelte/no-navigation-without-resolve` is off for the desktop SPA (no base
    path).

## Test results

- 2026-12-19 Phase 0 baseline: pnpm check ✅, test:js ✅ (6), go test ✅, pytest ✅ (14), cargo test ✅.
- 2026-12-19 Phase 1/2: `cargo test` ✅ 34 passed, 1 ignored (worker round-trip); clippy ✅;
  dive-telemetry crate ✅ 45 passed; desktop `svelte-check` ✅ 0 errors; eslint ✅; vitest ✅ (2);
  `vite build` ✅; `tauri dev` launched ✅.

## Known bugs

- None recorded. Watch: `tauri-plugin-dialog` Rust crate was bumped to 2.9 to match the npm
  plugin (`cargo add tauri-plugin-dialog@2.9`); confirm `cargo build` after `Cargo.lock` update.

## Blockers

- Google Drive import needs Google OAuth client credentials (not available). Plan: implement
  the provider boundary (`source = GOOGLE_DRIVE`, `source_ref = file id`) with a fake provider
  test and document setup.
- No real GoPro/underwater footage on this machine for end-to-end verification; the worker
  agent was asked to fetch a short CC-licensed clip into `fixtures/real/` (gitignored).
