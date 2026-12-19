# @reefchronicle/web

Public and organizational website: Svelte 5 + SvelteKit 2 (adapter-node), Tailwind CSS v4 and
daisyUI 5 with the ReefChronicle ocean themes (`reef-light`, `reef-dark`). It never processes
video; everything comes from the Go API through the typed client in `@reefchronicle/api-client`.

```sh
pnpm dev:web                                  # http://localhost:5173 (needs the API on :8080)
pnpm --filter @reefchronicle/web check | lint | test | build
pnpm --filter @reefchronicle/web test:e2e     # Playwright against the running API + seed data
```

Develop against real data:

```sh
export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"
pnpm dev:infra
cd services/api && export DATABASE_URL='postgres://reefchronicle:reefchronicle-dev-only@localhost:5432/reefchronicle?sslmode=disable'
go run ./cmd/seed && go run ./cmd/api
```

Then sign in at http://localhost:5173/login and pick a dev persona.

## Authentication

Backend-for-frontend OIDC: `/auth/login` starts the authorization-code + PKCE flow against
`OIDC_ISSUER_URL` (default: the API's embedded dev issuer), `/auth/callback` exchanges the code
and stores the tokens in an AES-256-GCM encrypted, httpOnly, SameSite=Lax cookie, and
`hooks.server.ts` refreshes expiring tokens and attaches a bearer-authenticated API client to
`locals.api`. Tokens are never sent to the browser. See
[`docs/architecture/web.md`](../../docs/architecture/web.md).

| Env                   | Default                        | Notes                            |
| --------------------- | ------------------------------ | -------------------------------- |
| `API_BASE_URL`        | `http://localhost:8080`        | Server-side API origin           |
| `OIDC_ISSUER_URL`     | `${API_BASE_URL}/dev/oidc`     | Any OIDC issuer with discovery   |
| `OIDC_CLIENT_ID_WEB`  | `reefchronicle-web`            | Public client (PKCE, no secret)  |
| `WEB_PUBLIC_BASE_URL` | request origin                 | Redirect URI base behind proxies |
| `WEB_SESSION_SECRET`  | dev constant (refused in prod) | Cookie encryption key material   |

## Routes

`/` landing · `/login` · `/dives` (+`?mine=1`) · `/dives/[id]` · `/encounters/[id]` ·
`/species` · `/species/[id]` · `/sites` (Leaflet map, OSM tiles) · `/reef` · `/reef/[id]`
(history, side-by-side comparison) · `/projects` · `/projects/[id]` · `/orgs/[slug]` ·
`/review` (reviewers) · `/me`, `/me/passport`, `/me/impact`.
