# API contract

- **Source of truth:** [`services/api/openapi.yaml`](../../services/api/openapi.yaml) (OpenAPI 3.1),
  generated from [`services/api/openapi/generate.py`](../../services/api/openapi/generate.py).
  Edit the generator, run `python3 services/api/openapi/generate.py`, then `pnpm generate:api`.
- **TypeScript client:** `@reefchronicle/api-client` (`packages/api-client`), generated with
  `openapi-typescript`; runtime client `openapi-fetch`. CI fails if `schema.d.ts` is stale.
- **Go server:** `services/api/internal/httpapi` + `internal/modules/*`. The test
  `TestRoutesAreDocumentedInOpenAPI` fails if any registered route/method is missing from the spec.

## Authentication

Bearer access tokens (JWT) from an OAuth2/OIDC issuer using the authorization-code flow with
PKCE. The API validates signature (JWKS), issuer, audience (`OIDC_AUDIENCE`) and expiry.
Users are created on first authenticated request (issuer + subject).

- Production: `AUTH_MODE=oidc`, `OIDC_ISSUER_URL=https://your-issuer` (any compliant provider).
- Development: the embedded issuer at `http://localhost:8080/dev/oidc` ([ADR-0011](../adr/0011-dev-oidc-issuer.md)).
  Discovery: `/dev/oidc/.well-known/openid-configuration`. Personas and a curl example are in
  [`services/api/README.md`](../../services/api/README.md).

Public read endpoints (`security: []` in the spec) work anonymously and return only
`PUBLIC` / `PUBLIC_APPROXIMATE_LOCATION` records.

## Authorization and locations

Enforced server-side on every read and write, including lists and aggregates. Rules live in
`internal/authz`:

| Visibility                    | Readable by                                         |
| ----------------------------- | --------------------------------------------------- |
| `PRIVATE`                     | owner (and platform admins)                         |
| `ORGANIZATION_ONLY`           | active members of the owning organization           |
| `RESEARCH_ONLY`               | ORG_ADMIN, RESEARCHER, REVIEWER, PROFESSIONAL_DIVER |
| `PUBLIC_APPROXIMATE_LOCATION` | everyone; coordinates rounded to a 0.1° cell center |
| `PUBLIC`                      | everyone                                            |

Responses with coordinates carry `location_precision` (`FULL`, `APPROXIMATE`, `NONE`).
Monitoring plots, reef entities and `sensitive` sites never expose coordinates to viewers
without project access, even when `PUBLIC`. Missing or invisible records answer **404**.

## Conventions

- JSON everywhere; errors are RFC 9457 `application/problem+json` with `errors[]` field
  details; 409 version conflicts include `current` (the server's record).
- Pagination: `limit` (1–200, default 50) and opaque `cursor`; responses `{ items, next_cursor }`,
  newest first (UUIDv7 ids).
- Concurrency: send the current `version` on PUT/PATCH (body or `If-Match: "3"`).
- Append-only history: identifications, reviews, provenance events, visibility policies.
- Media: the API never receives video. `/media-assets/{id}/uploads` issues pre-signed URLs
  only with `consent: true` (plus `consent_original` for originals); originals are only ever
  downloadable by their owner.
- Rate limiting: token bucket per user (per IP when anonymous); 429 with `Retry-After`.

## Synchronization

- `POST /sync/push`: batch of `{ change_id, entity_type, entity_id, operation, base_version, payload }`.
  Each change is applied in its own transaction and answered `applied | conflict | rejected`.
  `change_id` makes replays idempotent; `base_version` 0 creates, otherwise it must equal the
  server version or the result is `conflict` with `current`. Updates merge partial payloads onto
  the stored record. Append-only types (`review`, `provenance_event`) never conflict. Duplicate
  reef entity codes within a project are reported as `conflict`.
- `GET /sync/pull?cursor=&limit=&entity_type=`: change feed since a sequence number, filtered to
  what the caller may read and redacted per viewer (plot/site coordinates). Returns `next_cursor`
  and `has_more`.
- `GET /sync/status`: server cursor and synchronizable entity types.

Synchronizable types: `dive`, `media_asset`, `telemetry_stream`, `encounter`, `video_track`,
`taxonomic_identification`, `dive_site`, `survey`, `persistent_reef_entity`, `observation`,
`match_proposal`, `contribution`, `bucket_list_item`, `review`, `provenance_event`.

## Taxonomy

`POST /taxa/resolve` looks a scientific name up in WoRMS (names, classification, vernaculars,
selected attributes) and OBIS (occurrence statistics), caches responses in PostgreSQL and
returns the taxon with sourced facts and attribution lines. Facts never come from a language
model; fields without a sourced value are absent and must be rendered as UNKNOWN.

## Changing the contract

1. Edit `services/api/openapi/generate.py` and regenerate `openapi.yaml`.
2. Implement or adjust handlers in `services/api/internal/modules/*` and the router.
3. `pnpm generate:api` and commit the regenerated `packages/api-client/src/schema.d.ts`.
4. `pnpm test:go && pnpm test:js`.
