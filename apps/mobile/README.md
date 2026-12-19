# @reefchronicle/mobile

Passive companion app (Expo SDK 58, expo-router, React Native, TypeScript strict) for iOS and
Android. It shows what divers synced from ReefChronicle Desktop: dive log, statistics, Marine
Life Passport and bucket list, dive sites, species biology, reef histories, conservation
projects and shared clips with track overlays. **It never imports or processes full dive
videos** (ADR-0008). Architecture: [docs/architecture/mobile.md](../../docs/architecture/mobile.md).

```sh
pnpm dev:mobile                                         # from the repo root (exports root .env)
pnpm --filter @reefchronicle/mobile check               # tsc (strict)
pnpm --filter @reefchronicle/mobile lint                # expo lint (ESLint 9, ADR-0008)
pnpm --filter @reefchronicle/mobile test                # Jest (jest-expo) + Testing Library
pnpm --filter @reefchronicle/mobile deps:check          # versions match the Expo SDK
pnpm --filter @reefchronicle/mobile export:bundle       # Metro bundle for iOS + Android
pnpm --filter @reefchronicle/mobile ios | android       # needs Xcode / Android SDK (dev build)
```

Run the API with seed data first (see `services/api/README.md`), then sign in with a dev
persona (for example **Dana Diver**, who owns the demo dives).

| Variable                      | Default                   | Notes                                    |
| ----------------------------- | ------------------------- | ---------------------------------------- |
| `EXPO_PUBLIC_API_BASE_URL`    | `http://localhost:8080`   | Android emulator: `http://10.0.2.2:8080` |
| `EXPO_PUBLIC_OIDC_ISSUER_URL` | `<API_BASE_URL>/dev/oidc` | Any OIDC issuer with PKCE in production  |
| `EXPO_PUBLIC_OIDC_CLIENT_ID`  | `reefchronicle-mobile`    | Public client, no secret                 |

## Expo Go vs development build

- **Expo Go** runs everything except the native map (sites fall back to a coordinate list).
- **Development build** (`pnpm --filter @reefchronicle/mobile ios|android` or `eas build
--profile development`) is needed for `react-native-maps` and is recommended for
  `expo-video` overlays and the `reefchronicle://auth` redirect on Android.

## Layout

```
src/app/            routes (expo-router): index, login, (tabs)/{log,stats,passport,explore,media,profile}
src/components/     UI primitives, OfflineBanner, TrackOverlay (react-native-svg), SiteMap
src/hooks/          useQuery (cached SWR), useMutation (offline queue), useOnline
src/lib/            api (typed client), auth (OIDC + PKCE), cache, overlay math, pkce, theme
src/__tests__/      Jest suites
```

- Add Expo-managed dependencies with `pnpm --filter @reefchronicle/mobile exec expo install <pkg>`.
- `ios/` and `android/` are generated (Continuous Native Generation). Don't commit or hand-edit them.
- Expo-specific agent guidance: [AGENTS.md](AGENTS.md).
