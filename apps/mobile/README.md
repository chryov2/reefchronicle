# @reefchronicle/mobile

Passive companion app (Expo SDK 58, expo-router, React Native, TypeScript) for iOS and Android:
dive log, species passport, processed and shared dives, sites and projects, offline cache.
**Mobile V1 never imports or processes full dive videos** (ADR-0008).

```sh
pnpm dev:mobile                                         # from the repo root (exports root .env)
pnpm --filter @reefchronicle/mobile lint | check        # expo lint, tsc
pnpm --filter @reefchronicle/mobile deps:check          # versions match the Expo SDK
pnpm --filter @reefchronicle/mobile export:bundle       # Metro bundle for iOS + Android
pnpm --filter @reefchronicle/mobile ios | android       # needs Xcode / Android SDK
```

- API base URL: `EXPO_PUBLIC_API_BASE_URL` (Android emulator: `http://10.0.2.2:8080`).
- Add Expo-managed dependencies with `pnpm expo install <pkg>`.
- `ios/` and `android/` are generated (Continuous Native Generation). Don't commit or hand-edit them.
- Expo-specific agent guidance: [AGENTS.md](AGENTS.md).
