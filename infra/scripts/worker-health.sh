#!/bin/sh
# Send a protocol v1 health request to the local AI worker and print the response.
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
printf '%s\n' '{"v":1,"id":"health","method":"health"}' |
	uv run --quiet --directory "$root/services/ai-worker" reefchronicle-worker
