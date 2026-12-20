# ReefChronicle: guidance for Claude Code

Local-first marine video and reef-monitoring platform. Heavy video/AI processing runs **only**
on the diver's desktop. The cloud backend handles metadata, orgs, projects and collaboration.
**Status: MVP implemented (phases 0–15). Read `DEVELOPMENT_PROGRESS.md` first; it lists what is verified and what is left.**

## Layout

- `apps/desktop`: Svelte 5 + SvelteKit 2 SPA (adapter-static) + `src-tauri/` Rust host (Tauri 2)
- `apps/web`: Svelte 5 + SvelteKit 2 (adapter-node). Public pages, dashboards
- `apps/mobile`: Expo SDK 58 / expo-router. Passive companion (see `apps/mobile/AGENTS.md`)
- `services/api`: Go modular monolith (chi, pgx, slog). Contract: `services/api/openapi.yaml`
- `services/ai-worker`: Python (uv). NDJSON worker, spec in `docs/ai/worker-protocol.md`
- `packages/{shared-types,validation,api-client}`: source-only TS packages
- `docs/architecture/*`, `docs/adr/*`: read the relevant doc before changing a boundary

## Commands

```sh
pnpm install                 # JS deps (pnpm 12; release-age policy on)
pnpm dev:stack               # infra + migrations + seed + API in one command
pnpm dev:infra               # Postgres/PostGIS + MinIO (Docker)
pnpm dev:api | dev:web | dev:desktop | dev:mobile
pnpm worker:health           # NDJSON health round-trip with the Python worker
pnpm lint                    # prettier, eslint, expo lint, gofmt+vet, ruff, rustfmt+clippy
pnpm check                   # svelte-check / tsc
pnpm test                    # vitest, go test -race, pytest, cargo test
pnpm test:worker-bridge      # Rust ↔ Python round-trip
pnpm build
pnpm build:desktop-app       # packaged worker (uv sidecar, ADR 0015) + tauri build → .app/.dmg
pnpm generate:api            # after editing services/api/openapi.yaml
pnpm format
```

Scoped: `pnpm --filter @reefchronicle/<web|desktop|mobile> <script>`; `go -C services/api test ./...`;
`uv run --directory services/ai-worker pytest`; `cargo test --manifest-path apps/desktop/src-tauri/Cargo.toml`.

## Non-negotiable rules

1. **No heavy AI/video processing in the cloud, Go API or web app.** Inference lives in `services/ai-worker` only.
2. **Original video stays local by default.** Uploading originals, thumbnails or clips requires explicit user action. Mobile V1 never imports or processes full dive videos.
3. **No raw frames or video bytes through Svelte or Tauri IPC**, and **no binary data on worker stdout**. Exchange large data by local file path. Worker stdout is protocol-only; logs go to stderr.
4. **Model-agnostic:** domain logic uses adapter interfaces (Detector, Segmenter, Tracker, TaxonomyClassifier, EmbeddingExtractor, ReIdentifier). Never couple to SAM 2, Grounding DINO or any specific model.
5. **AI output is never verified truth.** Every claim has a verification state (`AI_UNVERIFIED`, `USER_CONFIRMED`, `COMMUNITY_REVIEWED`, `EXPERT_VERIFIED`, `REJECTED`), starts `AI_UNVERIFIED`, and unverified results are labeled in the UI.
6. **Provenance is mandatory:** source video + timestamp/frame, user, model family + exact checkpoint/version, confidence, date, edits, review history, source of manual data.
7. **Never overwrite scientific history.** Edits and reviews are appended.
8. **Show uncertainty honestly:** display the most specific confident rank ("Acropora sp."), and return matches as ranked candidates with component scores.
9. **No invented biology.** Taxonomic facts come from provider adapters (WoRMS, OBIS) with source. Unknown values are `UNKNOWN`.
10. **Privacy:** default `PRIVATE`. Authorization is enforced server-side. Sensitive reef/restoration coordinates never become public automatically.
11. **Never assume video has GPS or depth.** Metadata may come from manual entry, video metadata or dive-computer files (FIT/UDDF/CSV), and records its source.
12. **Cloud-neutral:** S3 API only, standard OIDC/PKCE, plain PostgreSQL+PostGIS. No vendor lock-in.
13. **Never commit** secrets, `.env`, videos or model weights. **Never download models** in tests or CI.

## Domain terms (keep distinct)

- **Video Track:** an object followed through a **single video** (jump to "08:32 Green Sea Turtle").
- **Animal Sighting:** a mobile-animal observation in a dive. Never assume the same individual across dives.
- **Persistent Reef Entity:** a stable reef object across surveys (`COR-0027`). The entity and its per-survey **observations** are separate records.

## Conventions and gotchas

- Stay on **SvelteKit 2** (ADR-0009) and **TypeScript ~6.0**. Upgrades need a new ADR.
- SvelteKit config is inline in each app's `vite.config.ts` (no `svelte.config.js`).
- Don't add `minimumReleaseAgeExclude` entries. Pick versions that pass pnpm's release-age policy.
- Mobile: use `pnpm expo install <pkg>` for Expo-managed deps. Mobile pins ESLint 9 (ADR-0008).
- Keep every API route in `openapi.yaml`. A Go test enforces it, and CI checks the generated TS client is current.
- Rust checks need `apps/desktop/build` (Tauri embeds it). The root scripts build it if missing.
- Still out of scope (future versions): 3D/SLAM, COLMAP, acoustic/DVL positioning, calibrated growth, custom model training (exception: small linear probes on frozen backbones, ADR 0017), Redis, external queues, Kubernetes, microservices, cloud AI.
- The worker venv may hold the optional `ml` extra: use `uv run --no-sync` so it is not uninstalled.
- Desktop SQLite migrations live in `apps/desktop/src-tauri/src/db/migrations` (append only); API migrations in `services/api/migrations`.
- Packaging: `tauri.bundle.conf.json` (sidecar + resources) is merged only by `build:desktop-app`;
  keep it out of `tauri.conf.json` or `cargo test` will demand the sidecar binary.
- Ignored Rust tests need extra setup: worker round trips need `uv`; `live_sync` needs the API on :8080; `definition_of_completion` needs real models, network and the API.
- Record significant decisions as ADRs in `docs/adr/`.
