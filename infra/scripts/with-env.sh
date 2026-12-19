#!/bin/sh
# Run a command with variables from the repo-root .env exported (if the file exists).
# .env is sourced as shell: quote values that contain spaces.
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ -f "$root/.env" ]; then
	set -a
	# shellcheck disable=SC1091
	. "$root/.env"
	set +a
fi

exec "$@"
