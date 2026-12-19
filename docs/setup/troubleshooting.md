# Troubleshooting

## Desktop

**"FFmpeg not found"** (toast at launch, Settings shows it unavailable)
Install FFmpeg (`brew install ffmpeg`) and press **Settings → Detect again**. GUI apps on macOS
get a minimal `PATH`; the app also searches `/opt/homebrew/bin` and `/usr/local/bin`. To point
at a specific binary set `REEFCHRONICLE_FFMPEG` and `REEFCHRONICLE_FFPROBE` before launching.

**A clip shows "Original file is missing"**
The drive was unplugged or the file moved. Reconnect it and use **All media → Verify files**,
or **Locate…** in the clip inspector to relink. Relinking re-verifies the SHA-256 fingerprint.

**The video plays but says "proxy pending"**
The 720p proxy is still encoding (see **Processing**). The original plays meanwhile when WebKit
can decode it. HEVC 10-bit or exotic codecs may not decode until the proxy is ready.

**"AI worker did not answer" / worker not running**
Check **Settings → Local AI worker → Connect**. The worker is started with
`uv run --no-sync --project services/ai-worker reefchronicle-worker` in development; run that
command in a terminal to see its log (stderr). Set `REEFCHRONICLE_WORKER_CMD` to use another
interpreter. **Restart** kills and respawns it.

**Analysis says "mock only — demonstration data"**
PyTorch or the model weights are missing. Run `uv sync --extra ml --directory services/ai-worker`
and install models (Settings → Model catalogue, or `reefchronicle-worker --install …`). Mock
results are always labelled and never sync.

**Installing ML deps removed PyTorch again**
A plain `uv sync` or `uv run` without `--extra ml` re-syncs the environment and uninstalls the
optional extra. The desktop host always uses `uv run --no-sync` once the venv exists. Use
`uv run --no-sync …` yourself, or re-run `uv sync --extra ml`.

**Analysis is slow**
SAM 2 video tracking dominates (about 15 GPU seconds per tracked second per encounter on an M5
at 480 px). Lower `max_tracks`, analyse a time range, or use the OpenCV tracker adapter
(`REEFCHRONICLE_ADAPTER_TRACKER=opencv-flow`). On CPU-only machines expect several times longer.

**MPS errors on Apple Silicon**
`PYTORCH_ENABLE_MPS_FALLBACK=1` is set by the host. If a model still fails, force CPU with
`REEFCHRONICLE_DEVICE=cpu`. An accelerator out-of-memory error retries once on CPU
automatically and is recorded in provenance.

**Reset the local library**
Quit the app and delete `~/Library/Application Support/org.reefchronicle.desktop/`
(macOS) except `models/` if you want to keep downloaded weights. Original videos are never
stored there. To use a separate library, set `REEFCHRONICLE_LIBRARY_DIR`.

## Sync

**Sign-in opens the browser but nothing happens**
The desktop listens on `127.0.0.1` on a random port for the redirect. Firewalls that block
loopback connections break this. The issuer must allow loopback redirect URIs (the dev issuer
does; for production issuers register `http://127.0.0.1` for the desktop client).

**"dive has no date; set the date and time before sharing it"**
The server requires a dive start time. Set it on the dive page.

**Changes listed under "Rejected by the server"**
The error text comes from the API (validation or permission). Fix the record, then
**Retry rejected**. A child record (encounter, track) referencing a parent that failed is
rejected with "references a record that does not exist on the server".

**Conflicts**
The same record changed here and on the server. Choose **Keep mine** (re-sent on top of the
server version) or **Keep server version** (copied locally with provenance `SYNC`). Nothing is
resolved automatically.

## Backend

**`pnpm dev:stack` says Docker is not running**: start Docker Desktop / OrbStack / Colima.

**PostGIS image fails on Apple Silicon**: the compose file uses a multi-arch PostGIS image; if
you changed it, use an image that publishes `linux/arm64`.

**`/ready` reports `object_storage: unavailable`**: MinIO is down; `pnpm infra:logs`.

**Reset the database and object storage**: `pnpm infra:reset` (**deletes** local data), then
`pnpm dev:stack`.

## Web and mobile

**Web login loops back to /login**: the session cookie is signed with `WEB_SESSION_SECRET`; if you
changed it, clear cookies for localhost:5173.

**Mobile cannot reach the API**: `EXPO_PUBLIC_API_BASE_URL` must be reachable from the device.
Android emulator: `http://10.0.2.2:8080`; physical device: your machine's LAN IP.

**Map or video does not show in Expo Go**: native maps, the `reefchronicle://auth` redirect on
Android and the video player need a development build (`npx expo run:ios|android`).

**`pnpm install` complains about build scripts**: approved builds are listed under
`allowBuilds` in `pnpm-workspace.yaml`.
