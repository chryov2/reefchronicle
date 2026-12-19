# 0008. Mobile as a passive Expo companion

- Status: Accepted
- Date: 2026-11-16

## Context

Divers want their logbook, species passport and processed dives on their phones, plus
notifications, project following, site browsing and social sharing. Phones are poor at
processing multi-GB dive videos (thermal limits, storage, battery) and the desktop owns that
workflow.

## Decision

- `apps/mobile` uses **React Native with Expo** (SDK 58, expo-router, TypeScript), scaffolded by
  the official `create-expo-app` default template and reset to a blank app.
- Mobile is a **passive companion**: it shows processed dives, selected or shared videos,
  segmentation overlays, sites and projects, with an offline cache. **Mobile V1 does not import
  or process full dive videos.**
- It talks to the API through `@reefchronicle/api-client`. The base URL is
  `EXPO_PUBLIC_API_BASE_URL`.
- Native folders are generated (Continuous Native Generation). `ios/` and `android/` are not
  committed.
- Bundle identifiers: `org.reefchronicle.mobile` (a placeholder until a domain is confirmed).
- `apps/mobile` pins **ESLint 9** because `eslint-config-expo` 58 depends on
  `eslint-plugin-react` 7.x, which doesn't support ESLint 10. Revisit when it does.

## Consequences

- No camera-ingest pipeline on mobile. Any future capture feature needs a new ADR.
- Validation in CI is lint, typecheck, `expo install --check` and a Metro bundle export.
  Native simulator builds are not part of CI.
- Expo does not read the monorepo root `.env` on its own. `pnpm dev:mobile` exports it via
  `infra/scripts/with-env.sh`.

## Alternatives considered

- **Bare React Native:** more native maintenance with no current need.
- **Flutter / native apps:** would not share TS types or the API client.
- **Svelte-based mobile (Capacitor):** weaker native integration for future offline media
  caching and notifications.
