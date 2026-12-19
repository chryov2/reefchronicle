#!/bin/sh
# Run the Go API integration tests against the local Docker PostgreSQL (dedicated test db).
set -eu
root="$(cd "$(dirname "$0")/../.." && pwd)"
export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"
cd "$root"
docker compose --project-directory . -f infra/docker/compose.yaml up -d --wait postgres minio
export TEST_DATABASE_URL="${TEST_DATABASE_URL:-postgres://${POSTGRES_USER:-reefchronicle}:${POSTGRES_PASSWORD:-reefchronicle-dev-only}@localhost:${POSTGRES_PORT:-5432}/reefchronicle_test?sslmode=disable}"
exec go -C services/api test -race -count=1 "$@" ./internal/httpapi/
