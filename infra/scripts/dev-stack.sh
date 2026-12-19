#!/bin/sh
# One command for the shared backend in development:
#   PostgreSQL/PostGIS + MinIO (Docker), migrations, idempotent demo seed, then the Go API.
# Web, desktop and mobile are started separately (see docs/setup/getting-started.md).
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
cd "$root"

if ! command -v docker >/dev/null 2>&1 && [ -x /Applications/Docker.app/Contents/Resources/bin/docker ]; then
	PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"
	export PATH
fi
if ! docker info >/dev/null 2>&1; then
	echo "Docker is not running. Start Docker Desktop (or OrbStack/Colima) and retry." >&2
	exit 1
fi

if [ -f "$root/.env" ]; then
	set -a
	# shellcheck disable=SC1091
	. "$root/.env"
	set +a
fi
: "${DATABASE_URL:=postgres://reefchronicle:reefchronicle-dev-only@localhost:5432/reefchronicle?sslmode=disable}"
export DATABASE_URL

echo "→ starting PostgreSQL/PostGIS and MinIO"
docker compose --project-directory . -f infra/docker/compose.yaml up -d --wait
echo "→ migrating and seeding demo data (idempotent)"
go -C services/api run ./cmd/seed
echo "→ API on http://localhost:${API_ADDR#:}  (dev sign-in: http://localhost:8080/dev/oidc/authorize)"
exec go -C services/api run ./cmd/api
