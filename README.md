# ReefChronicle

A local-first marine video and reef-monitoring platform. It connects recreational and
professional divers, dive operators, conservation organizations, researchers and expert
reviewers.

Divers import underwater video on their **desktop**, where **local AI** detects, segments,
tracks and proposes identifications for marine life and reef structures, with confidence and
provenance. A shared **cloud-neutral backend** synchronizes derived metadata, organizations,
conservation projects and shared content. **Original video stays on the diver's computer by
default.**

> **Status: Phase 0 (foundation).** Scaffolding, health checks, boundaries, CI and
> architecture docs exist. No computer vision, matching or recognition is implemented yet.

## Architecture at a glance

| Part      | Path                 | Stack                                       | Role                                                                   |
| --------- | -------------------- | ------------------------------------------- | ---------------------------------------------------------------------- |
| Desktop   | `apps/desktop`       | Tauri 2 (Rust) + Svelte 5 / SvelteKit 2 SPA | Primary app: import, local processing, review                          |
| AI worker | `services/ai-worker` | Python 3.13, uv                             | Local inference behind swappable adapters; NDJSON over stdin/stdout    |
| API       | `services/api`       | Go, chi, pgx, slog, OpenAPI                 | Modular monolith: sync, orgs, projects, sharing. Never processes video |
| Web       | `apps/web`           | Svelte 5 / SvelteKit 2 (adapter-node)       | Public reef pages, dashboards, administration                          |
| Mobile    | `apps/mobile`        | Expo SDK 58 / React Native                  | Passive companion: logbook, species passport, shared dives             |
| Shared TS | `packages/*`         | TypeScript 6                                | `shared-types`, `validation` (zod), `api-client` (generated)           |
| Infra     | `infra/docker`       | Docker Compose                              | PostgreSQL 18 + PostGIS 3.7, MinIO-compatible S3                       |

Read more: [system](docs/architecture/system.md) · [data flow](docs/architecture/data-flow.md) ·
[local processing](docs/architecture/local-processing.md) · [AI](docs/architecture/ai.md) ·
[privacy](docs/architecture/privacy.md) · [sync](docs/architecture/sync.md) ·
[ADRs](docs/adr/README.md) · [worker protocol](docs/ai/worker-protocol.md) · [API](docs/api/README.md)

## Prerequisites

| Tool                                                        | Version                                                                                  | Used for                                    |
| ----------------------------------------------------------- | ---------------------------------------------------------------------------------------- | ------------------------------------------- |
| Node.js                                                     | 26 (see `.nvmrc`; ≥ 24.3)                                                                | All JS/TS apps                              |
| pnpm                                                        | 12.21.0 (`packageManager`)                                                               | Workspace management                        |
| Go                                                          | 1.27+ (an older Go with `GOTOOLCHAIN=auto` downloads it)                                 | API                                         |
| Rust                                                        | stable (1.90+) via rustup, plus `rustfmt`, `clippy`                                      | Tauri desktop host                          |
| uv                                                          | 0.13+                                                                                    | Python worker (uv installs Python 3.13)     |
| Docker with Compose v2 (Docker Desktop, OrbStack or Colima) | recent                                                                                   | PostgreSQL/PostGIS and MinIO                |
| Xcode / Android Studio                                      | optional                                                                                 | Running mobile builds on simulators/devices |
| Linux only                                                  | WebKitGTK 4.1 and other [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/) | Desktop builds                              |

## Setup

```sh
cp .env.example .env            # optional: every value has a dev default
pnpm install
uv sync --directory services/ai-worker
pnpm dev:infra                  # PostgreSQL/PostGIS + MinIO (requires Docker)
pnpm dev:api                    # http://localhost:8080/health
```

Then in separate terminals: `pnpm dev:web`, `pnpm dev:desktop` or `pnpm dev:mobile`.

## Commands

| Command                          | What it does                                                    |
| -------------------------------- | --------------------------------------------------------------- |
| `pnpm dev:web`                   | Web app on http://localhost:5173                                |
| `pnpm dev:desktop`               | Tauri desktop app (frontend on :1420)                           |
| `pnpm dev:mobile`                | Expo dev server (Metro :8081)                                   |
| `pnpm dev:api`                   | Go API on :8080 (loads root `.env`)                             |
| `pnpm dev:infra`                 | Start PostgreSQL/PostGIS + MinIO and wait until healthy         |
| `pnpm infra:down` / `infra:logs` | Stop infra / follow logs                                        |
| `pnpm infra:reset`               | **Deletes** local DB and object-storage volumes                 |
| `pnpm worker:health`             | Send a protocol `health` request to the Python worker           |
| `pnpm lint`                      | Prettier, ESLint (+ expo lint), gofmt/vet, ruff, rustfmt/clippy |
| `pnpm format`                    | Format everything (prettier, gofmt, ruff, rustfmt)              |
| `pnpm check`                     | Type-check all TS projects (svelte-check / tsc)                 |
| `pnpm test`                      | Vitest, `go test -race`, pytest, `cargo test`                   |
| `pnpm test:worker-bridge`        | Rust ↔ Python worker round-trip (needs uv)                      |
| `pnpm build`                     | Build web, desktop frontend and API binary                      |
| `pnpm build:desktop-app`         | Full Tauri bundle for the current OS                            |
| `pnpm generate:api`              | Regenerate the TS API types from `services/api/openapi.yaml`    |

Each part also has its own commands (for example `pnpm --filter @reefchronicle/mobile export:bundle`,
or `uv run pytest` in `services/ai-worker`).

## Service ports

| Service                                    | Port            |
| ------------------------------------------ | --------------- |
| Web (Vite dev)                             | 5173            |
| Desktop frontend (Vite dev / Tauri devUrl) | 1420 (HMR 1421) |
| API                                        | 8080            |
| PostgreSQL/PostGIS                         | 5432            |
| MinIO S3 API / console                     | 9000 / 9001     |
| Expo Metro                                 | 8081            |

Compose binds ports to `127.0.0.1`. Override them in `.env`.

## Repository layout

```
apps/
  desktop/          SvelteKit 2 SPA + src-tauri/ (Rust host, worker bridge)
  web/              SvelteKit 2 (adapter-node)
  mobile/           Expo / expo-router
services/
  api/              Go API: cmd/api, internal/{config,httpapi,platform/postgres}, openapi.yaml
  ai-worker/        Python worker: src/reefchronicle_worker, tests
packages/
  shared-types/     Domain enums and protocol types (no deps)
  validation/       zod schemas for trust boundaries
  api-client/       openapi-typescript types + openapi-fetch client
infra/
  docker/           compose.yaml
  scripts/          with-env.sh, worker-health.sh, ensure-desktop-frontend.sh
docs/
  architecture/     system, data-flow, local-processing, privacy, ai, sync
  adr/              Architecture Decision Records
  api/              API contract notes
  ai/               Worker protocol spec
.github/workflows/  CI
```

## Non-negotiables

Local-first processing. No AI or video processing in the cloud, Go or web. Original video
local by default. Model-agnostic adapters. Provenance and verification states on every claim.
Server-side authorization. Sensitive coordinates never public by default. Details are in
[CLAUDE.md](CLAUDE.md) and the [ADRs](docs/adr/README.md).
