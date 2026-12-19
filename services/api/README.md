# services/api

ReefChronicle shared backend: a Go modular monolith (chi, pgx, log/slog) on PostgreSQL +
PostGIS. **It never processes video or runs AI.**

```sh
pnpm dev:api                     # from the repo root (loads root .env)
go test -race ./...              # from services/api
go vet ./... && gofmt -l .
docker build -t reefchronicle-api services/api
```

| Env                                 | Default                       | Notes                                         |
| ----------------------------------- | ----------------------------- | --------------------------------------------- |
| `API_ADDR`                          | `:8080`                       |                                               |
| `DATABASE_URL`                      | (unset)                       | Without it, `/ready` reports `not_configured` |
| `LOG_LEVEL` / `LOG_FORMAT`          | `info` / `text`               | `json` for production                         |
| `API_SHUTDOWN_TIMEOUT`              | `10s`                         | Graceful shutdown                             |
| `OIDC_ISSUER_URL` / `OIDC_AUDIENCE` | (unset) / `reefchronicle-api` | Auth boundary; not enforced in Phase 0        |

Endpoints are defined in [`openapi.yaml`](openapi.yaml): `GET /health`, `GET /ready`.
