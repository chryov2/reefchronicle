# ReefChronicle

A local-first marine video, recreational diving, citizen-science and coral-conservation
platform. Divers import underwater video on their **desktop**, where **local AI** detects,
segments, tracks and proposes identifications for marine life and reef structures. They review
the results, build a personal **Marine Life Passport**, and can contribute **reef observations**
to conservation projects that follow individual coral colonies over years. A cloud-neutral
backend shares only what the diver selects. **Original video never leaves the diver's computer
unless they explicitly upload it.**

> **Status: MVP implemented.** All 16 development phases have working code and automated tests.
> See [DEVELOPMENT_PROGRESS.md](DEVELOPMENT_PROGRESS.md) for exactly what was verified, how, and
> what remains.

## What it does

| Area                    | Highlights                                                                                                                                                                                        |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Media library (desktop) | MP4/MOV/GoPro import by reference (never copied), streaming SHA-256, duplicate detection, ffprobe metadata, thumbnails, filmstrips, 720p proxies, relinking, Google Drive download-then-import    |
| Dive log                | Every field editable, per-field provenance, FIT/UDDF/CSV dive-computer import, GoPro GPMF extraction, clock-based video alignment with manual offset, synced depth/temperature profile            |
| Local AI                | Long-lived Python worker, jobs with progress, cancel, resume and retries; OWLv2 / Grounding DINO detection, SAM 2.1 segmentation and tracking, DINOv2 embeddings, BioCLIP taxonomy (MPS/CUDA/CPU) |
| Player                  | Frame stepping, speed, fullscreen, encounter timeline, outline / fill / spotlight / box overlays synced by presentation time, click-to-track                                                      |
| Identification          | Per-rank confidence shown honestly ("Acropora sp."), confirm / correct / reject with append-only history, sourced WoRMS/OBIS biology with "Unknown" where nothing is sourced                      |
| Passport                | Species and genera with first/last sighting, encounters, locations, bucket list; AI-unverified sightings kept separate                                                                            |
| Reef monitoring         | Projects, sites, plots, surveys, observations, persistent entities (`COR-0001`), ranked match candidates with component scores, explicit decisions, longitudinal history and comparison           |
| Sync                    | Offline-first outbox, idempotent push, versioned conflicts resolved explicitly, pull feed, consented thumbnails; only selected dives; mock results never sync                                     |
| Backend                 | Go modular monolith, PostgreSQL + PostGIS, S3 (MinIO), OIDC (dev issuer locally), server-side authorization and location generalization, OpenAPI with generated TS client                         |
| Web                     | Public and organization site: shared dives, species, site map, reef histories, projects, org dashboards, review queue, impact, passport                                                           |
| Mobile                  | Expo companion: log, stats, passport, explore, shared clips with overlays, offline cache                                                                                                          |
| Research                | Validation module comparing appearance-only, location-only and combined re-identification with leakage-safe survey splits, bootstrap CIs, CSV and charts                                          |

## Quick start

```sh
cp .env.example .env
pnpm install
uv sync --directory services/ai-worker
pnpm dev:stack          # Docker PostgreSQL/PostGIS + MinIO, migrations, demo seed, API on :8080
pnpm dev:desktop        # in another terminal
pnpm dev:web            # http://localhost:5173
pnpm dev:mobile         # Expo
```

Real AI models, the first desktop session, tests and ports:
**[docs/setup/getting-started.md](docs/setup/getting-started.md)**. Problems:
**[docs/setup/troubleshooting.md](docs/setup/troubleshooting.md)**.

## Architecture

| Part      | Path                 | Stack                                       | Role                                                                   |
| --------- | -------------------- | ------------------------------------------- | ---------------------------------------------------------------------- |
| Desktop   | `apps/desktop`       | Tauri 2 (Rust) + Svelte 5 / SvelteKit 2 SPA | Workstation: import, local processing, review, local SQLite, sync      |
| AI worker | `services/ai-worker` | Python 3.13, PyTorch, OpenCV, uv            | Local inference behind swappable adapters; NDJSON jobs protocol        |
| API       | `services/api`       | Go, chi, pgx, PostGIS, S3, OIDC             | Accounts, orgs, projects, sharing, sync, taxonomy cache. Never runs AI |
| Web       | `apps/web`           | SvelteKit 2, Tailwind 4, daisyUI 5          | Public pages and organization dashboards                               |
| Mobile    | `apps/mobile`        | Expo SDK 58, React Native                   | Passive companion; never imports or processes full videos              |
| Shared TS | `packages/*`         | TypeScript 6                                | `shared-types`, `validation` (zod), `api-client` (generated)           |
| Infra     | `infra/`             | Docker Compose                              | PostgreSQL 18 + PostGIS, MinIO-compatible S3                           |

Docs: [product requirements](docs/product/requirements.md) ·
[system](docs/architecture/system.md) · [domain model](docs/architecture/domain-model.md) ·
[local processing](docs/architecture/local-processing.md) · [AI](docs/architecture/ai.md) ·
[models](docs/ai/models.md) · [worker protocol](docs/ai/worker-protocol.md) ·
[telemetry](docs/architecture/telemetry.md) · [privacy](docs/architecture/privacy.md) ·
[sync](docs/architecture/sync.md) · [web](docs/architecture/web.md) ·
[mobile](docs/architecture/mobile.md) · [API](docs/api/README.md) · [ADRs](docs/adr/README.md) ·
[Google Drive setup](docs/setup/google-drive.md)

## Commands

| Command                     | What it does                                                     |
| --------------------------- | ---------------------------------------------------------------- |
| `pnpm dev:stack`            | Infra + migrations + seed + API (one command)                    |
| `pnpm dev:desktop`          | Tauri desktop app                                                |
| `pnpm dev:web`              | Web app on :5173                                                 |
| `pnpm dev:mobile`           | Expo dev server                                                  |
| `pnpm build:desktop-app`    | Desktop installer with the packaged AI worker (unsigned)         |
| `pnpm lint` / `pnpm check`  | Prettier, ESLint, gofmt/vet, ruff, rustfmt/clippy / type checks  |
| `pnpm test`                 | Vitest, Go, pytest, cargo unit tests                             |
| `pnpm test:worker-bridge`   | Rust ↔ Python worker round trips with mock adapters              |
| `pnpm test:api-integration` | Go API against Docker PostgreSQL + MinIO                         |
| `pnpm test:e2e:web`         | Playwright against the running stack                             |
| `pnpm test:worker-ml`       | Real-model tests on local hardware                               |
| `pnpm test:e2e:desktop`     | Full definition-of-completion run (real models, WoRMS, live API) |
| `pnpm validate …`           | Scientific validation CLI                                        |
| `pnpm generate:api`         | Regenerate the TS client from `services/api/openapi.yaml`        |
| `pnpm infra:reset`          | **Deletes** local database and object storage                    |

## Principles

Local-first processing; no AI or video processing in the cloud. Original video local by default.
Model-agnostic adapters. Every AI output is a claim with a verification state and provenance;
scientific history is append-only. Uncertainty shown honestly; no invented biology. Private by
default, authorization enforced server-side, sensitive reef coordinates never public
automatically. Details: [CLAUDE.md](CLAUDE.md) and the [ADRs](docs/adr/README.md).

## Licences of bundled data

Real-footage test fixtures are downloaded on demand, not committed (CC BY 4.0, Dominique
Pelletier / Ifremer, via Wikimedia Commons; see
[ATTRIBUTION.md](services/ai-worker/fixtures/real/ATTRIBUTION.md)). Taxonomy data comes from
WoRMS (CC BY 4.0) and OBIS at run time with attribution. Model licences are listed in
[docs/ai/models.md](docs/ai/models.md).
