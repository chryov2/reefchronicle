# services/api

ReefChronicle shared backend: a Go modular monolith (chi, pgx, log/slog) on PostgreSQL +
PostGIS with S3-compatible object storage. **It never processes video or runs AI.** Heavy
work happens on the diver's desktop; this service stores derived metadata, organizations,
conservation projects, reef histories and synchronization state, and enforces authorization.

## Run locally

```sh
export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"   # macOS Docker Desktop CLI
pnpm dev:infra                                   # PostgreSQL 18 + PostGIS 3.6, MinIO (from repo root)
cd services/api
export DATABASE_URL='postgres://reefchronicle:reefchronicle-dev-only@localhost:5432/reefchronicle?sslmode=disable'
go run ./cmd/migrate                             # optional: the API also migrates on startup
go run ./cmd/seed                                # idempotent demo data (org, project, plots, COR-000x history, dives)
go run ./cmd/api                                 # http://localhost:8080
```

Or from the repo root: `pnpm dev:api` (loads `.env`).

### Signing in (development)

Outside production the API embeds a development OpenID Connect issuer (ADR-0011):

| Endpoint  | URL                                                               |
| --------- | ----------------------------------------------------------------- |
| Discovery | `http://localhost:8080/dev/oidc/.well-known/openid-configuration` |
| Authorize | `http://localhost:8080/dev/oidc/authorize` (persona picker page)  |
| Token     | `http://localhost:8080/dev/oidc/token` (PKCE S256, refresh)       |
| JWKS      | `http://localhost:8080/dev/oidc/jwks`                             |
| Userinfo  | `http://localhost:8080/dev/oidc/userinfo`                         |

Clients run the standard authorization-code + PKCE flow against it (`client_id` is any string;
redirect URIs must be `https://`, loopback/LAN `http://`, `reefchronicle://` or `exp://`).
The picker offers five personas that `cmd/seed` wires into the demo organization:

| Persona        | Subject          | Role in "Reef Guardians" |
| -------------- | ---------------- | ------------------------ |
| Dana Diver     | `dev-diver`      | CONTRIBUTOR (owns dives) |
| Sam Secondo    | `dev-diver-2`    | none (stranger)          |
| Ola Organizer  | `dev-org-admin`  | ORG_ADMIN                |
| Rae Researcher | `dev-researcher` | RESEARCHER               |
| Vic Verifier   | `dev-reviewer`   | REVIEWER                 |

Quick token for curl (no browser):

```sh
code_verifier=$(openssl rand -base64 48 | tr -d '=+/' | cut -c1-64)
challenge=$(printf %s "$code_verifier" | openssl dgst -sha256 -binary | openssl base64 -A | tr '+/' '-_' | tr -d '=')
code=$(curl -si "http://localhost:8080/dev/oidc/authorize?response_type=code&client_id=curl&redirect_uri=http://127.0.0.1:9/cb&code_challenge=$challenge&code_challenge_method=S256&user=dev-diver" | sed -n 's/.*code=\([^&[:space:]]*\).*/\1/p')
token=$(curl -s -X POST http://localhost:8080/dev/oidc/token -d grant_type=authorization_code -d code=$code -d code_verifier=$code_verifier -d client_id=curl | python3 -c 'import sys,json;print(json.load(sys.stdin)["access_token"])')
curl -s -H "Authorization: Bearer $token" http://localhost:8080/me
```

In production set `AUTH_MODE=oidc` and `OIDC_ISSUER_URL` to any standards-compliant issuer
(Keycloak, Dex, Auth0, Entra, Cognito…). The API refuses `AUTH_MODE=dev` when `APP_ENV=production`.

## Configuration

| Env                                 | Default                            | Notes                                                                       |
| ----------------------------------- | ---------------------------------- | --------------------------------------------------------------------------- |
| `APP_ENV`                           | `development`                      | `development`, `test` or `production`                                       |
| `API_ADDR`                          | `:8080`                            |                                                                             |
| `API_PUBLIC_BASE_URL`               | `http://localhost:8080`            | Used as the dev issuer URL prefix                                           |
| `DATABASE_URL`                      | (unset)                            | Without it data routes answer 503 and `/ready` is `not_ready`               |
| `AUTH_MODE`                         | `dev` (non-production) / `oidc`    | `dev` = embedded issuer; refused in production                              |
| `OIDC_ISSUER_URL` / `OIDC_AUDIENCE` | (dev issuer) / `reefchronicle-api` | Any OIDC issuer; tokens must carry the audience                             |
| `DEV_OIDC_KEY_FILE`                 | (ephemeral key)                    | Persist the dev signing key across restarts                                 |
| `ADMIN_EMAILS`                      | (none)                             | Comma-separated emails granted platform ADMIN on first sign-in              |
| `S3_*`                              | MinIO dev values                   | Endpoint, region, bucket, keys, path style, `S3_SIGNED_URL_TTL`             |
| `CORS_ALLOWED_ORIGINS`              | web/desktop/mobile dev origins     | Comma-separated                                                             |
| `RATE_LIMIT_PER_SECOND` / `_BURST`  | `20` / `60`                        | Token bucket per user (or per IP when anonymous)                            |
| `TAXONOMY_PROVIDERS_ENABLED`        | `true`                             | WoRMS/OBIS lookups; `WORMS_BASE_URL`, `OBIS_BASE_URL`, `TAXONOMY_CACHE_TTL` |
| `LOG_LEVEL` / `LOG_FORMAT`          | `info` / `text`                    | `json` for production                                                       |
| `API_SHUTDOWN_TIMEOUT`              | `10s`                              |                                                                             |

## Layout

```
cmd/api            server (migrates on startup)      cmd/migrate   apply migrations     cmd/seed   demo dataset
migrations/        embedded SQL (0001_foundation.sql)
openapi/generate.py → openapi.yaml                    (edit the generator, then `pnpm generate:api`)
internal/
  config           env → Config (refuses dev auth in production)
  auth             bearer verification (JWKS, any issuer), Principal in context
  authz            policy: ownership, roles, visibility, location precision + generalization
  entity           generic versioned store: optimistic concurrency, soft delete, visibility SQL,
                   change log for sync, REST handlers (POST/GET/PUT/PATCH/DELETE)
  httpx            problem+json, decoding/validation, keyset pagination
  httpapi          router, middleware (request id, logging, CORS, auth, rate limit), sync registry
  platform/        postgres (pool + struct mapper), migrate, s3 (presign), oidc (dev issuer), ids (UUIDv7)
  modules/
    users          /me, profiles, bucket list, principal resolver (upsert on first request)
    orgs           organizations, memberships
    projects       conservation projects, dive sites, monitoring plots, surveys
    dives          dives (+ per-field provenance), media asset metadata, telemetry, alignments
    media          consented pre-signed uploads/downloads (originals owner-only)
    analysis       encounters, video tracks, append-only identifications, Marine Life Passport
    taxonomy       taxa cache, sourced facts, WoRMS/OBIS adapters with DB cache + rate limits
    reef           persistent reef entities (COR-0027), observations, match proposals, reviews, history
    contributions  offers, consent, review, impact metrics
    provenance     append-only events and visibility policies
    sync           push (idempotent, versioned, conflicts) / pull (cursor feed, redacted)
    ops            /health, /ready
```

Every write goes through `internal/entity`, which records a `sync_changes` row, so REST edits
and desktop pushes share one change feed.

## Tests

```sh
go vet ./... && gofmt -l .
go test -race ./...                                   # unit tests (no database needed)
# integration tests (migrations from empty, permission matrix, sensitive locations, sync, codes, media consent):
TEST_DATABASE_URL='postgres://reefchronicle:reefchronicle-dev-only@localhost:5432/reefchronicle_test?sslmode=disable' go test -race ./internal/httpapi/
```

The integration suite creates `reefchronicle_test` if needed and **resets its public schema**
on every run. `sh infra/scripts/api-integration-test.sh` runs it with the Docker CLI on PATH.

## Conventions

- Routes must be in `openapi.yaml` (test-enforced); regenerate the TS client afterwards.
- Lists: `limit` 1–200, opaque `cursor`, newest-first by UUIDv7 id. Collection responses are
  `{ items, next_cursor }`.
- Errors: RFC 9457 `application/problem+json`; 409 conflicts include `current`.
- Missing or invisible records answer 404, never 403, to avoid existence leaks.
- Append-only: identifications, reviews, provenance events, visibility policies.
