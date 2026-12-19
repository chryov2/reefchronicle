#!/bin/sh
# Packages the AI worker for the desktop installer (see apps/desktop/src-tauri/src/worker_bundle.rs):
#   apps/desktop/src-tauri/resources/worker/  worker wheel, hash-pinned requirements, manifest
#   apps/desktop/src-tauri/binaries/uv-<target-triple>   uv sidecar (copied from this machine)
# No Python, PyTorch or model weights are bundled; the app installs them on explicit request.
set -eu
root=$(CDPATH= cd -- "$(dirname -- "$0")/../.." && pwd)
tauri="$root/apps/desktop/src-tauri"
out="$tauri/resources/worker"
worker="$root/services/ai-worker"

command -v uv >/dev/null 2>&1 || { echo "uv is required (https://docs.astral.sh/uv/)" >&2; exit 1; }
triple=${TAURI_TARGET_TRIPLE:-$(rustc -vV | sed -n 's/^host: //p')}

rm -rf "$out"
mkdir -p "$out" "$tauri/binaries"
echo "→ building worker wheel"
uv build --quiet --wheel --directory "$worker" --out-dir "$out"
rm -f "$out/.gitignore"
echo "→ exporting hash-pinned requirements from uv.lock"
uv export --quiet --directory "$worker" --frozen --no-dev --no-emit-project --no-header \
	--format requirements-txt -o "$out/requirements.txt"
uv export --quiet --directory "$worker" --frozen --no-dev --no-emit-project --no-header --extra ml \
	--format requirements-txt -o "$out/requirements-ml.txt"

uv_bin=$(command -v uv)
ext=""
case "$triple" in *windows*) ext=".exe" ;; esac
cp "$uv_bin" "$tauri/binaries/uv-$triple$ext"
chmod +x "$tauri/binaries/uv-$triple$ext"

version=$(sed -n 's/^version = "\(.*\)"/\1/p' "$worker/pyproject.toml" | head -1)
uv_version=$(uv --version | awk '{print $2}')
cat > "$out/manifest.json" <<JSON
{
  "worker_version": "$version",
  "uv_version": "$uv_version",
  "python": "3.13",
  "target": "$triple",
  "built_at": "$(date -u +%Y-%m-%dT%H:%M:%SZ)"
}
JSON
echo "→ packaged worker $version with uv $uv_version for $triple"
ls -lh "$out" "$tauri/binaries/uv-$triple$ext" | sed 's/^/   /'
