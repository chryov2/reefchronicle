# Architecture Decision Records

Short records of significant decisions. Supersede an ADR with a new one instead of rewriting
history.

| ADR                                         | Title                                                   | Status   |
| ------------------------------------------- | ------------------------------------------------------- | -------- |
| [0001](0001-pnpm-monorepo.md)               | pnpm monorepo without a build orchestrator              | Accepted |
| [0002](0002-tauri-desktop.md)               | Tauri 2 desktop with a Rust host and SvelteKit SPA      | Accepted |
| [0003](0003-local-python-ai-worker.md)      | Local Python AI worker over versioned NDJSON            | Accepted |
| [0004](0004-go-modular-monolith-api.md)     | Go modular monolith for the shared backend              | Accepted |
| [0005](0005-postgresql-postgis.md)          | PostgreSQL + PostGIS                                    | Accepted |
| [0006](0006-local-first-video-policy.md)    | Local-first video policy                                | Accepted |
| [0007](0007-s3-compatible-storage.md)       | S3-compatible object storage (MinIO-compatible in dev)  | Accepted |
| [0008](0008-mobile-passive-companion.md)    | Mobile as a passive Expo companion                      | Accepted |
| [0009](0009-svelte5-sveltekit2.md)          | Svelte 5 + SvelteKit 2 + TypeScript 6                   | Accepted |
| [0010](0010-provenance-and-verification.md) | Provenance and verification as first-class data         | Accepted |
| [0011](0011-dev-oidc-issuer.md)             | Embedded development OIDC issuer (never in production)  | Accepted |
| [0012](0012-desktop-sqlite-in-rust-host.md) | Desktop data in SQLite owned by the Rust host           | Accepted |
| [0013](0013-offline-sync-protocol.md)       | Offline-first sync with explicit conflicts              | Accepted |
| [0014](0014-model-defaults.md)              | Default model adapters                                  | Accepted |
| [0015](0015-packaged-ai-worker.md)          | Packaged AI worker (uv sidecar, on-demand env)          | Accepted |
| [0016](0016-bioclip-2-default.md)           | BioCLIP 2 default taxonomy classifier                   | Accepted |
| [0017](0017-bleaching-probe.md)             | Trained linear probe for possible-bleaching suggestions | Accepted |
| [0018](0018-lookalike-names.md)             | Applying a person's identification to look-alikes       | Accepted |

## Template

```markdown
# NNNN. Title

- Status: Proposed | Accepted | Superseded by NNNN
- Date: YYYY-MM-DD

## Context

## Decision

## Consequences

## Alternatives considered
```
