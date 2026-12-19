# 0004. Go modular monolith for the shared backend

- Status: Accepted
- Date: 2026-11-16

## Context

The backend synchronizes metadata, manages organizations and projects, serves shared/public
content and caches taxonomy. It does **not** process video or run AI. It must be easy to
operate, cloud-neutral and secure by default.

## Decision

- **Go**, one deployable binary (`services/api/cmd/api`), organized as a **modular monolith**:
  `internal/<module>` packages with explicit boundaries. No microservices.
- Standard `net/http` with the **chi** router, **pgx** (`pgxpool`) for PostgreSQL, **log/slog**
  for structured logging (text or JSON), env-only configuration with dev defaults.
- REST/JSON described by an **OpenAPI 3.1** contract (`services/api/openapi.yaml`). Go handlers
  are hand-written for now. A test asserts every route is documented. Server codegen is
  deferred.
- `GET /health` (liveness, dependency-free) and `GET /ready` (pings PostgreSQL, 503 when not
  ready). The pool connects lazily so the API starts while the DB is down.
- A distroless, non-root container image (`services/api/Dockerfile`).
- OIDC configuration (`OIDC_ISSUER_URL`, `OIDC_AUDIENCE`) is loaded, but token validation is
  not enforced in Phase 0.

## Consequences

- One process to deploy, observe and scale vertically first. Module boundaries keep a later
  split possible but not presumed.
- chi stays close to `net/http`, so handlers and middleware are standard.
- Migration tooling is still to be chosen in Phase 1 (see ADR-0005).

## Alternatives considered

- **Microservices:** operational cost without a scaling or organizational need.
- **Node/TS backend:** would share types with clients, but Go gives a simpler deploy artifact,
  strong concurrency and stable tooling for a long-lived service. Types are shared via OpenAPI
  instead.
- **BaaS (Supabase, Firebase):** violates provider neutrality and server-side authorization
  control requirements.
