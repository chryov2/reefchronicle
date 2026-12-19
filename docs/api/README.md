# API contract

- **Source of truth:** [`services/api/openapi.yaml`](../../services/api/openapi.yaml) (OpenAPI 3.1).
- **TypeScript client:** `@reefchronicle/api-client` (`packages/api-client`). Types are
  generated with `openapi-typescript` (`pnpm generate:api`). The runtime client is
  `openapi-fetch`. CI fails if the generated `schema.d.ts` is out of date.
- **Go server:** handlers are hand-written in `services/api/internal/httpapi`. A test
  (`TestRoutesAreDocumentedInOpenAPI`) fails if a registered route is missing from the spec.
  Server code generation (for example oapi-codegen) is deferred until the API surface grows.

## Conventions

- REST + JSON. `application/json` responses.
- Operational endpoints: `GET /health` (liveness, no dependencies), `GET /ready` (readiness,
  checks PostgreSQL, 503 when not ready).
- Authentication: bearer access tokens from an OAuth2/OIDC issuer (PKCE clients). Declared as
  `bearerAuth` in the spec; not enforced in Phase 0. Operational endpoints are `security: []`.
- Authorization (visibility, membership) is decided server-side, per request.
- Never add endpoints that accept video for AI processing; see
  [ADR-0006](../adr/0006-local-first-video-policy.md).

## Changing the contract

1. Edit `services/api/openapi.yaml`.
2. Implement or adjust handlers in `services/api/internal/httpapi`.
3. `pnpm generate:api` and commit the regenerated `packages/api-client/src/schema.d.ts`.
4. `pnpm test:go && pnpm test:js`.
