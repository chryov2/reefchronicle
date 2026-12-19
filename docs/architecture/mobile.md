# Mobile companion

`apps/mobile` is a passive companion (ADR-0008). It reads and lightly edits what divers have
synchronized to the shared API. All heavy work (video import, AI, tracking, matching) stays on
the desktop.

## What mobile never does

- Never imports, uploads or processes full dive videos. It only plays short preview clips and
  thumbnails that the owner explicitly shared, through short-lived signed URLs from
  `GET /media-assets/{id}/derivatives/{THUMBNAIL|PREVIEW_CLIP}/url`.
- Never runs inference, segmentation or re-identification.
- Never depends on the desktop being online: it talks to the API only.
- Never enforces privacy itself. The API filters and generalizes coordinates; the app only
  labels what it receives (`location_precision`: exact, approximate or withheld).
- Never invents biology. Species facts come from the API's WoRMS/OBIS cache with their source;
  missing fields render as `UNKNOWN`.

## Navigation (expo-router)

```
index            → redirects to /login or /(tabs)/log
login            OIDC sign-in
(tabs)/log       dive list (search) → [id] detail (metadata, provenance, encounters, footage,
                 telemetry summary) → edit/[id] basic metadata edit
(tabs)/stats     totals computed from synced dives and the passport
(tabs)/passport  species/genera seen (first/last sighting, counts, sites, verification) + bucket list
(tabs)/explore   sites (map or list) · species → [id] biology · reef → [id] history · projects → [id]
(tabs)/media     shared clips → [id] player with track overlay · encounter/[id] identification
(tabs)/profile   identity, memberships, impact metrics, sharing, cache reset, sign out
```

Verification states are always visible next to every claim (`AI · unverified`,
`Confirmed by diver`, `Community reviewed`, `Expert verified`, `Rejected`). Track overlays drawn
by mock adapters are amber and labelled "demonstration data".

## Authentication

- Authorization code + PKCE (S256) with `expo-auth-session` against
  `EXPO_PUBLIC_OIDC_ISSUER_URL` (discovery), client `EXPO_PUBLIC_OIDC_CLIENT_ID`, redirect
  `reefchronicle://auth`. Defaults point at the API's development issuer (ADR-0011).
- Tokens live in `expo-secure-store` (Keychain/Keystore; `localStorage` on web). Access tokens
  are refreshed with the refresh token 60 s before expiry; a failed refresh signs the user out.
- `createApi` (openapi-fetch, typed from `services/api/openapi.yaml`) injects the bearer token.
  `unwrap()` turns RFC 9457 problems into `ApiError` (`status`, `title`, `detail`, field
  `errors`, and `current` on 409) and network failures into status `0` (offline).

## Offline caching and sync

- **Reads:** `useQuery` wraps `ResponseCache.swr` (AsyncStorage). Cached JSON renders
  immediately, then revalidates; when the network fails the cached value stays on screen with
  a "cached data from …" notice. Keys are scoped by the signed-in subject so accounts never
  see each other's cache. Data re-validates automatically when connectivity returns.
- **Writes:** `useMutation` sends requests directly when online. Offline (or on a network
  failure) the request is appended to `MutationQueue` and replayed in order on reconnect.
  Dive edits carry `version`, so a replay against a newer server record returns 409 instead of
  overwriting it; permanent 4xx failures are dropped and reported in the offline banner,
  transient ones (offline, 429, 5xx) stay queued. The edit screen resolves 409 explicitly:
  the diver reloads the server values and re-applies.
- Media is never cached by the app beyond the platform's normal image/video caches.

## Video overlays

The API serves, per video track, the time span (`start_s`, `end_s`), the first box
(`bbox_first`, normalized `[x, y, w, h]`) and `keyframes`: per-frame geometry the desktop
downsampled at sync time (about 10 per second, every visibility change, polygons of at most 64
vertices, at most 1200 entries / 512 KiB; masks stay on the desktop). `lib/overlay.ts` interpolates keyframes by
presentation time (never by frame index), handles occlusion (`visible: false`) and letterboxing
(`contentRect`), and `TrackOverlay` draws polygons or boxes with `react-native-svg` over
`expo-video`, synchronized through the player's `timeUpdate` events (100 ms). Tracks synced
before keyframes existed fall back to the first box held across the span.

## Tests

`pnpm --filter @reefchronicle/mobile test` (jest-expo): PKCE (RFC 7636 vector, base64, expiry,
JWT decode), API wrapper (bearer injection, problem mapping, offline), cache and mutation queue
(SWR, prefix invalidation, ordered replay, transient vs permanent errors), overlay math
(interpolation, occlusion, letterboxing) and component rendering (verification badges,
empty/error states, busy buttons, overlay visibility).
