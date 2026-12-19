# System architecture

ReefChronicle is a **local-first** marine video and reef-monitoring platform. Divers process
underwater video on their own desktop computer. A shared backend handles synchronized metadata,
organizations, conservation projects and collaboration.

Status: **Phase 0** (foundation). Only scaffolding, health checks and boundaries exist.

## Components

```
┌──────────────────────── Diver's desktop (offline-capable) ────────────────────────┐
│                                                                                   │
│  apps/desktop (Svelte 5 + SvelteKit 2 SPA)    UI only: no frames, no video bytes  │
│        │  Tauri IPC (small JSON)                                                  │
│        ▼                                                                          │
│  apps/desktop/src-tauri (Rust host)           orchestration, filesystem, SQLite*  │
│        │  NDJSON over stdin/stdout (control)       │  spawns                      │
│        ▼                                           ▼                              │
│  services/ai-worker (Python)  ◄── local file paths ──►  FFmpeg/ffprobe*           │
│        │  reads original video directly from disk                                │
│        ▼                                                                          │
│  Local workspace: original video (never leaves by default), derived artifacts*    │
└───────────────────────────────────────────┬───────────────────────────────────────┘
                                            │ HTTPS/JSON: derived metadata only*
                                            │ (thumbnails/clips only with explicit consent)
                                            ▼
┌──────────────────────────── Shared backend (cloud-neutral) ───────────────────────┐
│  services/api (Go modular monolith, chi, pgx)   ──►  PostgreSQL + PostGIS         │
│                                                 ──►  S3-compatible object storage*│
└───────────────────────────────────────────┬───────────────────────────────────────┘
                     REST/JSON (OpenAPI)    │
              ┌─────────────────────────────┴───────────────────┐
              ▼                                                 ▼
  apps/web (SvelteKit 2, adapter-node)              apps/mobile (Expo / React Native)
  public reef pages, dashboards, admin              passive companion: logbook, passport,
  never runs video AI                               shared content; never imports full video
```

`*` = planned; not implemented in Phase 0.

| Component                       | Responsibility                                                                    | Must never                                                               |
| ------------------------------- | --------------------------------------------------------------------------------- | ------------------------------------------------------------------------ |
| `apps/desktop` (Svelte)         | UI for import, review, exploration                                                | Receive raw frames or video bytes                                        |
| `apps/desktop/src-tauri` (Rust) | Process orchestration, filesystem, local DB, sync client                          | Run model inference itself                                               |
| `services/ai-worker` (Python)   | Detection, segmentation, tracking, classification, embeddings, re-ID via adapters | Write anything but protocol messages to stdout. Depend on network access |
| `services/api` (Go)             | Auth boundary, metadata sync, orgs/projects, sharing, taxonomy cache              | Process video or run AI                                                  |
| `apps/web` (SvelteKit)          | Public/shared pages, dashboards, administration                                   | Run heavy video AI                                                       |
| `apps/mobile` (Expo)            | Dive log, species passport, view processed/shared content                         | Import or process full dive videos (V1)                                  |
| `packages/*`                    | Shared TS types, zod validation, generated API client                             | Contain app-specific logic                                               |

## Domain terminology (mandatory)

These are distinct concepts and must stay distinct in code, schema and UI.

- **Video Track**: an object followed through a **single video** (turtle, ray, fish, coral,
  diver, restoration structure). It lets the diver jump back to an encounter (for example,
  "08:32 Green Sea Turtle" seeks to the timestamp and shows the segmentation and track).
- **Animal Sighting**: an observation of a mobile animal during a dive. Never assume an animal
  seen on another dive is the same individual.
- **Persistent Reef Entity**: a physical reef object believed to persist across surveys
  (coral colony, coral patch, restoration colony or frame, stable landmark), for example
  `COR-0027`. The entity and its **observations** (July 2027, Jan 2028, ...) are separate
  records. Linking an observation to an entity is a reviewable claim with confidence and
  provenance.

See [ai.md](ai.md) for verification states, uncertainty and provenance.

## Technology choices

Recorded as ADRs in [`docs/adr`](../adr/README.md).

- Monorepo with pnpm workspaces. No Turborepo/Nx ([ADR-0001](../adr/0001-pnpm-monorepo.md)).
- Desktop: Tauri 2 with a Rust host and a SvelteKit SPA ([ADR-0002](../adr/0002-tauri-desktop.md)).
- Local Python AI worker over versioned NDJSON ([ADR-0003](../adr/0003-local-python-ai-worker.md)).
- Go modular monolith API ([ADR-0004](../adr/0004-go-modular-monolith-api.md)) on PostgreSQL +
  PostGIS ([ADR-0005](../adr/0005-postgresql-postgis.md)).
- Local-first video policy ([ADR-0006](../adr/0006-local-first-video-policy.md)).
- S3-compatible object storage, MinIO-compatible in development
  ([ADR-0007](../adr/0007-s3-compatible-storage.md)).
- Mobile as a passive Expo companion ([ADR-0008](../adr/0008-mobile-passive-companion.md)).
- Svelte 5 + SvelteKit 2 + TypeScript 6 ([ADR-0009](../adr/0009-svelte5-sveltekit2.md)).
- Provenance and verification as first-class data
  ([ADR-0010](../adr/0010-provenance-and-verification.md)).

## Authentication boundary

Standard OAuth2/OIDC with PKCE for all three clients (web, desktop, mobile are public clients).
The API validates bearer access tokens against a configured issuer (`OIDC_ISSUER_URL`,
`OIDC_AUDIENCE`). It is provider-neutral: any compliant issuer works. **Phase 0 loads this
configuration but enforces nothing and deploys no identity server.** Authorization (visibility,
organization membership, research access) is always enforced server-side
([privacy.md](privacy.md)).

## Extension points the architecture must not block

These are not implemented. The data model and boundaries must leave room for them.

- **Video inputs:** V1 is local MP4/MOV/GoPro files and Google Drive downloads to local disk.
  Later: Insta360, DJI and other cameras. Import adapters normalize to a local file plus
  extracted metadata.
- **Dive metadata:** entered manually, extracted from video metadata, or imported from
  dive-computer telemetry (FIT, UDDF, CSV). **Never assume video contains GPS or depth.**
  Every metadata field records its source.
- **Localization:** V1 is manual (Site → Monitoring Plot → approximate depth/location →
  visual similarity → candidate Persistent Reef Entities). Later: visual SLAM,
  photogrammetry, local reef XYZ coordinates, COLMAP/PyCOLMAP, landmark recognition, repeat
  survey alignment, DVL, USBL/LBL. Model positions as optional, typed by coordinate frame and
  method, with uncertainty.
- **Taxonomy:** provider adapters (WoRMS, OBIS, ...). Facts carry their source, and unknown
  values (for example lifespan) are explicitly `UNKNOWN`.

## Local development ports

| Service                                   | Port            |
| ----------------------------------------- | --------------- |
| Web (Vite dev)                            | 5173            |
| Desktop frontend (Vite dev, Tauri devUrl) | 1420 (HMR 1421) |
| API                                       | 8080            |
| PostgreSQL/PostGIS                        | 5432            |
| MinIO S3 API / console                    | 9000 / 9001     |
| Expo Metro                                | 8081            |
