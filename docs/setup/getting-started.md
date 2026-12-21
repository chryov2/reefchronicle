# Getting started

Exact commands to run every part of ReefChronicle locally. Tested on macOS (Apple Silicon);
Linux works with the Tauri prerequisites, Windows is untested.

## 1. Prerequisites

| Tool                                 | Version used here | Notes                                         |
| ------------------------------------ | ----------------- | --------------------------------------------- |
| Node.js                              | 26 (`.nvmrc`)     |                                               |
| pnpm                                 | 12.21             | `corepack enable` or the standalone installer |
| Go                                   | 1.27              |                                               |
| Rust                                 | stable ≥ 1.90     | plus `rustfmt`, `clippy`                      |
| uv                                   | 0.13              | installs Python 3.13 for the worker           |
| FFmpeg + ffprobe                     | 6 or newer        | macOS: `brew install ffmpeg`                  |
| Docker (Desktop, OrbStack or Colima) | Compose v2        | PostgreSQL/PostGIS + MinIO                    |
| Xcode / Android Studio               | optional          | only for native mobile builds                 |

On macOS, Docker Desktop's CLI may not be on `PATH`:
`export PATH="/Applications/Docker.app/Contents/Resources/bin:$PATH"`.

## 2. Install

```sh
cp .env.example .env                       # optional; every value has a dev default
pnpm install
uv sync --directory services/ai-worker     # worker with mock adapters only (tests, CI)
```

Real AI models (local, never in CI):

```sh
uv sync --extra ml --directory services/ai-worker
uv run --no-sync --directory services/ai-worker reefchronicle-worker \
  --install owlv2-base sam2.1-hiera-tiny sam2.1-hiera-small dinov2-small bioclip-2
```

Models are explicit, bounded downloads (about 2.8 GB total) into the desktop library's
`models/` folder. Sources, licences and sizes: [docs/ai/models.md](../ai/models.md).

## 3. Run

Shared backend (Docker infra, migrations, demo seed, API on :8080), one command:

```sh
pnpm dev:stack
```

Then, each in its own terminal:

```sh
pnpm dev:desktop     # Tauri desktop app (the processing workstation)
pnpm dev:web         # http://localhost:5173
pnpm dev:mobile      # Expo; press i / a for a simulator, or scan the QR code
```

Development sign-in uses the API's built-in OIDC issuer (never enabled in production). Personas:
`dev-diver`, `dev-diver-2`, `dev-org-admin`, `dev-researcher`, `dev-reviewer`. In the desktop
app use **Sync & sharing → Sign in**; on the web use **Log in**.

## 4. A first end-to-end session (desktop)

1. **Dives → New dive**, set date and site.
2. **Import footage** → choose MP4/MOV files or scan a memory card folder. Files stay where they
   are; the app fingerprints them, reads metadata and builds a 720p proxy.
3. Optional: on the dive page, **Import FIT / UDDF / CSV** from your dive computer.
4. Open a clip, **Run AI analysis**. Encounters appear on the timeline and in the list.
5. Click an encounter: the overlay follows it; confirm, correct or reject the identification;
   **Add to passport**. Sourced biology (WoRMS/OBIS) appears below.
6. For a coral or reef structure: **Reef observation** in the inspector → project → plot →
   **Find matches** → confirm or create a new entity. See **Reef entities** for its history.
7. **Share** the dive (dive page) and **Sync now** (Sync & sharing). Only that dive's metadata
   and analysis results upload. The original video never does.
8. See the shared dive on the web app (`/dives?mine=1`) and in the mobile app (Log tab).

## 5. Release build (desktop installer)

```sh
pnpm build:desktop-app    # packages the worker, then `tauri build` → .app/.dmg (unsigned)
```

The installer carries `uv` and the worker wheel with hash-pinned requirements (ADR 0015), but no
Python or PyTorch. On first use, open **Settings → AI worker → Set up**: Python and the worker
download once (about 100 MB) into the library folder. **Set up with AI runtime** adds PyTorch
and the model libraries (several GB). Models are then installed from the same panel.
`REEFCHRONICLE_WORKER_CMD` still overrides the worker command.

## 6. Tests

```sh
pnpm lint && pnpm check && pnpm test     # JS/TS, Go, Python, Rust unit tests
pnpm test:worker-bridge                  # Rust ↔ Python worker round-trips (mock adapters)
pnpm test:api-integration                # Go API against Docker PostgreSQL + MinIO
pnpm test:e2e:web                        # Playwright; needs `pnpm dev:stack` running
pnpm --filter @reefchronicle/mobile test # Jest
pnpm test:worker-ml                      # real models (local hardware, models installed)
pnpm test:e2e:desktop                    # full definition-of-completion run: real models,
                                         # WoRMS, live API (needs dev:stack and the CC fixtures:
                                         # uv run --directory services/ai-worker python scripts/fetch_real_fixtures.py)
```

## 7. Scientific validation

```sh
pnpm validate synthetic /tmp/rc-demo/dataset.json      # SYNTHETIC data: tests the software only
pnpm validate run /tmp/rc-demo/dataset.json --out /tmp/rc-demo/results
open /tmp/rc-demo/results/report.html
```

Real datasets come from **Research → Export from my reef observations** in the desktop app
(only human-confirmed entity links) or from your own CSV/JSON; see
[the module docstring](../../services/ai-worker/src/reefchronicle_worker/validation.py).

## 8. Ports

| Service            | Port        |
| ------------------ | ----------- |
| Web                | 5173        |
| Desktop dev server | 1420 / 1421 |
| API                | 8080        |
| PostgreSQL/PostGIS | 5432        |
| MinIO S3 / console | 9000 / 9001 |
| Expo Metro         | 8081        |
