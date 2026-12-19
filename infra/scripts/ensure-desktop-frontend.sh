#!/bin/sh
# Tauri's generate_context! embeds the frontend at compile time, so cargo check/clippy/test
# fail unless apps/desktop/build exists. Build it once if it is missing.
set -eu

root="$(cd "$(dirname "$0")/../.." && pwd)"
if [ ! -f "$root/apps/desktop/build/index.html" ]; then
	pnpm --dir "$root" --filter @reefchronicle/desktop build
fi
