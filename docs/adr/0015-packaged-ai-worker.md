# 0015. Packaged AI worker: uv sidecar with on-demand environment

- Status: Accepted
- Date: 2026-12-19

## Context

Release builds must run the Python AI worker without the repository or a developer setup.
The ML runtime (PyTorch, transformers, open_clip) is several GB, differs by platform (MPS,
CUDA, CPU), and must not be required just to install the app. Models are already explicit
downloads.

## Decision

- The installer carries the `uv` binary as a Tauri sidecar (`externalBin`) and, under
  `resources/worker/`, the worker wheel plus `requirements.txt` and `requirements-ml.txt`.
  These are exported from `uv.lock` with hashes (`infra/scripts/package-worker.sh`), and no
  Python, PyTorch or weights are bundled.
- **Settings → AI worker → Set up** starts the `worker_setup` job. It creates
  `<library>/worker-env` with uv-managed Python under `<library>/python`, installs the pinned
  base dependencies (`--require-hashes`) and the wheel, runs a protocol health check, then writes
  a completion marker. The AI runtime is a separate, explicit choice that installs
  `requirements-ml.txt`.
- uv runs with `UV_NO_CONFIG`, a library-local cache and `only-managed` Python. It never touches
  the user's own Python or uv configuration.
- Worker resolution: `REEFCHRONICLE_WORKER_CMD`, then the completed packaged environment, then
  (debug builds only) `uv run` on the in-repo worker.
- The packaging config lives in `tauri.bundle.conf.json`, merged only by
  `pnpm build:desktop-app`, so `cargo test` and `tauri dev` need no sidecar.

## Consequences

- The installer is about 22 MB (DMG, macOS arm64). First AI use needs network: about 100 MB for
  Python and base dependencies, plus the runtime when chosen.
- Installs are reproducible (hash-locked); a new app version with a new worker shows
  "Update" in Settings.
- Uninstalling the app leaves the library folder, including the environment, as it does for
  user data.
- The bundled `uv` is the packager's binary, so a release must be built on each target
  platform (or with `TAURI_TARGET_TRIPLE` and a matching `uv`).
- Code signing and notarization are not configured; the build is unsigned.

## Alternatives considered

- **PyInstaller / frozen worker:** one self-contained binary, but the ML runtime would be
  bundled (multi-GB installer, per-accelerator builds) or impossible to add later.
- **Bundling python-build-standalone with a prebuilt venv:** works offline, but it is large and
  needs per-platform relocation fixes; uv already manages standalone Pythons.
- **Requiring a system Python:** fragile and contrary to a one-click desktop app.
