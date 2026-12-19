# 0001. pnpm monorepo without a build orchestrator

- Status: Accepted
- Date: 2026-11-16

## Context

ReefChronicle spans a Tauri desktop app, a SvelteKit web app, an Expo mobile app, a Go API and
a Python worker. They share an API contract, domain types and terminology rules. All of them
change together, especially early on.

## Decision

- A single repository. JS/TS projects are pnpm workspaces (`apps/*`, `packages/*`). Go
  (`services/api`) and Python (`services/ai-worker`) use their native toolchains (Go modules,
  uv) and are driven from root `package.json` scripts.
- **No Turborepo or Nx.** pnpm's `--filter` and `-r` cover current needs. Add an orchestrator
  only when build times demonstrably require caching.
- Internal TS packages are source-only (`exports` → `src/index.ts`). Vite and Metro compile
  them, so there is no package build step.
- pnpm's minimum-release-age supply-chain policy stays on. We don't add bypass entries; we wait
  for versions to mature.

## Consequences

- One PR can change contract, server and clients atomically, and CI checks them together.
- Root scripts call `go`, `uv` and `cargo`, so contributors need all toolchains for the full
  `pnpm lint`/`pnpm test`. CI splits jobs per toolchain.
- Source-only packages must stay framework-agnostic and free of Node-only APIs (they run in
  browsers, Tauri and React Native).

## Alternatives considered

- **Polyrepo:** contract drift and coordination overhead outweigh independence at this stage.
- **Turborepo/Nx:** extra configuration and concepts with no demonstrated build-time problem yet.
