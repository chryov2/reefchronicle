# Web application

`apps/web` is the public and organizational face of ReefChronicle. It is a thin, server-rendered
SvelteKit 2 app (Svelte 5 runes, adapter-node, Tailwind CSS v4 + daisyUI 5). All data comes
from the Go API via `@reefchronicle/api-client`; the web app holds no database and never
touches video. Authorization and location generalization happen in the API; the web app only
reflects what the API returns (for example `location_precision`).

## Authentication (BFF pattern)

```
browser ──GET /auth/login──► SvelteKit ──302──► issuer /authorize (PKCE S256, state, nonce)
browser ◄──302 /auth/callback?code&state── issuer
browser ──GET /auth/callback──► SvelteKit ──POST /token (code + verifier)──► issuer
                                   └─ GET /me (bearer) ──► API  (user is upserted)
                                   └─ Set-Cookie rc_session (AES-256-GCM, httpOnly, SameSite=Lax)
every request: hooks.server.ts unseals the cookie, refreshes near-expiry tokens with the
refresh token, and exposes `locals.user` + `locals.api` (bearer-authenticated client).
```

- `rc_login` (10 min) carries `state`, PKCE verifier, nonce and the post-login path; it is
  consumed by the callback. `state` mismatch → 400.
- `rc_session` (30 days) holds access/refresh/id tokens and a user summary. The browser never
  sees tokens; pages receive only `user` from `+layout.server.ts`.
- Secret: `WEB_SESSION_SECRET` (SHA-256 → AES key). The development default is refused when
  `NODE_ENV=production`.
- Logout clears the cookie (`POST /auth/logout`). Mutations are SvelteKit form actions, so
  SvelteKit's origin check provides CSRF protection; auth endpoints that mutate are POST.
- Any standards-compliant OIDC issuer works through discovery. Locally the API's embedded dev
  issuer is used; `/login` lists its personas and `/auth/login?user=<persona>` preselects one
  (the dev issuer ignores unknown users and shows its picker; real issuers ignore the param).

## Routes and data

| Route                               | Data (API)                                                                             | Access                          |
| ----------------------------------- | -------------------------------------------------------------------------------------- | ------------------------------- |
| `/`                                 | public projects, sites, encounters, health                                             | anyone                          |
| `/dives`, `/dives/[id]`             | dives, media (+signed thumbnail/preview URLs), telemetry, encounters + identifications | per visibility                  |
| `/encounters/[id]`                  | encounter, identification history, reviews, provenance, taxon facts; passport + review | per visibility                  |
| `/species`, `/species/[id]`         | taxa, facts with source/licence; absent facts rendered as UNKNOWN                      | anyone                          |
| `/sites`                            | sites with `location_precision`; approximate ones drawn as circles                     | anyone                          |
| `/reef`, `/reef/[id]`               | reef entities, history (observations, matches, reviews, taxonomy); observation reviews | signed-in members               |
| `/projects`, `/projects/[id]`       | projects, impact, plots, entities, sites, org fundraising link                         | anyone / members                |
| `/orgs/[slug]`                      | organization, projects, members, contributions awaiting review                         | anyone / members                |
| `/review`                           | unverified match proposals, identifications, observations; decisions via API           | REVIEWER, RESEARCHER, ORG_ADMIN |
| `/me`, `/me/passport`, `/me/impact` | profile (PATCH), passport, bucket list (POST/DELETE), impact, contributions            | signed-in                       |

Lists use the API's cursor pagination (`Pager.svelte`). Every claim shows a verification badge
(`VerificationBadge.svelte`); entity histories lead with the coverage note ("dates without
observations are coverage gaps, not evidence of change or loss") and the comparison view states
that images are uncalibrated.

## Theming

`src/app.css` registers two daisyUI themes built from the desktop tokens
(`apps/desktop/src/lib/styles/tokens.css`). The visitor's choice is a plain `rc_theme` cookie
applied as `data-theme` during SSR; without it the OS preference decides.

## Tests

- Vitest: PKCE vectors (RFC 7636 appendix B), cookie sealing/tampering, formatting helpers.
- Playwright (`pnpm --filter @reefchronicle/web test:e2e`, Chromium): landing, anonymous
  redirect, full PKCE login as `dev-diver` → my dives → private dive visible to owner and 404
  to anonymous, reviewer queue, species UNKNOWN rendering. Requires the API with seed data.
