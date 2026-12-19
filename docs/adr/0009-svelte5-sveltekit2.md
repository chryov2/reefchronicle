# 0009. Svelte 5 + SvelteKit 2 + TypeScript 6

- Status: Accepted
- Date: 2026-11-16

## Context

The architecture specifies **Svelte 5 + SvelteKit 2 + TypeScript** for web and desktop.
SvelteKit 3.0 was released on 2026-10-01 (3.2.0 current), and `sv` ≥ 1.0 scaffolds SvelteKit 3.
SvelteKit 2 remains maintained (`version-2` dist-tag, 2.70.4 released 2026-11-05).

TypeScript 7.0 (native compiler) is the npm `latest`, but `svelte-check` supports TS ≤ 6 and
`typescript-eslint` supports < 6.1.

## Decision

- Web and desktop use **Svelte 5 + SvelteKit 2** (`@sveltejs/kit ^2.70`), Vite 8,
  `@sveltejs/vite-plugin-svelte` 7, `adapter-node` 5 (web) and `adapter-static` 3 (desktop).
- Projects were scaffolded with **`sv@0.17.1`**, the last official `sv` release that generates
  SvelteKit 2. SvelteKit options are passed inline to `sveltekit()` in `vite.config.ts` (no
  `svelte.config.js`), as that template does.
- **TypeScript `~6.0`** everywhere in the JS workspace, including Expo, whose template pins
  `~6.0.3`.
- **No upgrade to SvelteKit 3 without a new ADR.** No concrete incompatibility forces it today.

## Consequences

- We stay on a maintained but non-latest major. Upgrading to SvelteKit 3 is a planned migration,
  triggered by end of maintenance for v2 or a needed v3 feature.
- Kit-2-compatible adapter lines must be kept (`adapter-node@5`, `adapter-static@3`).
  Dependency updates must not jump majors blindly.
- `openapi-typescript` 7 declares a `typescript ^5` peer. It generates correctly with TS 6, so a
  scoped `peerDependencyRules.allowedVersions` entry records that, and the CI drift check guards
  it.

## Alternatives considered

- **SvelteKit 3 now:** current stable, avoids a later migration, but contradicts the specified
  architecture without a forcing reason.
- **TypeScript 7:** blocked by svelte-check and typescript-eslint support.
