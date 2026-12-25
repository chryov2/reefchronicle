# ReefChronicle development progress

Resume guide for any Claude Code session. Read this first, then `CLAUDE.md`,
`docs/product/requirements.md`, `docs/architecture/domain-model.md` and
`docs/setup/getting-started.md`.

Last updated: 2026-12-19 (end of session 1).

## Summary

All sixteen phases (0–15) have working, tested code. The full "definition of completion"
workflow runs headlessly end to end with real models on Apple MPS, real WoRMS lookups and the
live API (see "End-to-end verification"). What has **not** been verified is listed under
"Not verified" below; the most important gap is that no person has clicked through the desktop,
web and mobile UIs with this data yet.

## Environment verified on this machine

- macOS, Apple M5 (arm64), 24 GB RAM, Xcode 27.3.
- Node 26.13.1, pnpm 12.21.0, Go 1.27.4, Rust 1.100, uv 0.13.8 (Python 3.13.5), FFmpeg 9.0.2.
- Docker Desktop 29.9.3 (CLI at `/Applications/Docker.app/Contents/Resources/bin`).
- Worker venv has the `ml` extra (torch 2.16.0, transformers 5.27.1). Installed models
  (2.6 GB) live in `~/Library/Application Support/org.reefchronicle.desktop/models`.
- Real-footage fixtures (CC BY 4.0, Ifremer via Wikimedia Commons) in
  `services/ai-worker/fixtures/real/` (gitignored; re-fetch with `scripts/fetch_real_fixtures.py`).

## Phase status

| Phase | Scope                                             | Status                 | Where                                                                         |
| ----- | ------------------------------------------------- | ---------------------- | ----------------------------------------------------------------------------- |
| 0     | Foundation                                        | ✅                     | repo scaffold, CI, ADRs 0001–0011                                             |
| 1     | SQLite, media library, ingestion, playback        | ✅                     | `apps/desktop/src-tauri/src/{db,media,jobs}`, `src/routes/{dives,media}`      |
| 2     | Camera metadata, dive log, telemetry              | ✅                     | `crates/dive-telemetry`, `src/telemetry.rs`, `TelemetryPanel`, `DepthProfile` |
| 3     | Worker lifecycle, jobs, adapters                  | ✅                     | `services/ai-worker`, `src/worker_manager.rs`, `src/jobs/worker_jobs.rs`      |
| 4     | Detection, segmentation, tracking                 | ✅                     | worker adapters (OWLv2, GDINO, SAM 2.1, OpenCV), `analyze_video`              |
| 5     | Interactive player and encounter timeline         | ✅                     | `VideoPlayer`, `OverlayLayer`, `Timeline`, `EncounterList/Inspector`          |
| 6     | Taxonomy and biological knowledge                 | ✅                     | BioCLIP/CLIP adapters, `src/taxonomy.rs` (WoRMS/OBIS), `BiologyPanel`         |
| 7     | Marine Life Passport                              | ✅                     | `src/passport.rs`, `src/routes/passport`                                      |
| 8     | Projects, sites, plots, persistent entities       | ✅                     | `src/reef.rs`, `src/db/reef.rs`, `src/routes/{projects,sites,reef}`           |
| 9     | Cross-dive matching, longitudinal comparison      | ✅                     | `reef_match` job, `MatchCandidates`, `ReefComparison`, `/reef/[id]`           |
| 10    | Go backend, auth, PostGIS, object storage         | ✅                     | `services/api` (73 paths, dev OIDC issuer, MinIO)                             |
| 11    | Sync, privacy, permissions, provenance            | ✅                     | `src/sync/`, `src/routes/sync`, API authz + location generalization           |
| 12    | Web application                                   | ✅                     | `apps/web`                                                                    |
| 13    | Mobile companion                                  | ✅                     | `apps/mobile`                                                                 |
| 14    | Integration, performance, accessibility, security | ✅ (partial, see gaps) | e2e tests, axe WCAG tests, provenance/privacy tests                           |
| 15    | Docs, demo data, scientific validation            | ✅                     | `docs/setup/*`, Go seed, `validation.py`, `src/routes/research`               |

## Test results (all actually executed on 2026-12-19)

| Suite                                                                      | Result                                         |
| -------------------------------------------------------------------------- | ---------------------------------------------- |
| `pnpm lint` (prettier, eslint, expo lint, gofmt/vet, ruff, rustfmt/clippy) | pass                                           |
| `pnpm check` (svelte-check, tsc for all packages and apps)                 | pass, 0 errors                                 |
| Rust desktop host (`cargo test --workspace`)                               | 57 passed, 8 ignored (opt-in, see below)       |
| Rust `dive-telemetry` crate                                                | 45 passed, 1 ignored (needs a real GoPro file) |
| Python worker (`pytest`)                                                   | 58 passed, 2 skipped (ML-gated)                |
| Python ML tests (`REEFCHRONICLE_ML_TESTS=1 pytest -m ml`)                  | 2 passed (real models, MPS)                    |
| Go API unit tests (`go test -race ./...`)                                  | pass                                           |
| Go API integration (`pnpm test:api-integration`, Docker PG + MinIO)        | pass                                           |
| Vitest: desktop 8, web 11, validation 4, api-client 2                      | all pass                                       |
| Jest mobile                                                                | 23 passed (5 suites)                           |
| Playwright web functional                                                  | 5 passed against live API + seed               |
| Playwright web accessibility (axe, WCAG 2.1 A/AA, light+dark)              | 12 passed after contrast fixes                 |
| `pnpm build` (web, desktop frontend, API binary)                           | pass                                           |
| Ignored Rust: worker health / long-lived worker round trips                | pass                                           |
| Ignored Rust: analyze_video e2e (mock adapters, real worker)               | pass                                           |
| Ignored Rust: reef_match e2e (real worker)                                 | pass                                           |
| Ignored Rust: real-model analysis on CC clip (MPS)                         | pass (3 encounters, 73 s for 6 s of video)     |
| Ignored Rust: WoRMS/OBIS live lookup                                       | pass                                           |
| Ignored Rust: live sync round trip against local API                       | pass                                           |
| Ignored Rust: `definition_of_completion` (all 20 steps)                    | pass (248 s)                                   |
| Playwright web: desktop-synced dive renders for owner, 404 anonymous       | pass                                           |

## End-to-end verification (`pnpm test:e2e:desktop`)

`apps/desktop/src-tauri/src/e2e_workflow.rs` walks all twenty steps of requirement 29 with the
real host code, the real worker and models on MPS, WoRMS and the live API, and writes
`$TMPDIR/reefchronicle-e2e-report.json`. Honest scope: the two "dives" are halves of one CC
clip; the dive-computer CSV is a hand-written test file; the detector found fish but no coral
in this clip, so the reef steps use an explicit, recorded "mark as reef feature"
reclassification.

Result of the final run (248 s total), all 20 steps passed:

| Step                       | Outcome                                                                                                                                                                  |
| -------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| 1 Launch                   | worker 0.2.0 on MPS, real adapters (`mock: false`)                                                                                                                       |
| 2–3 Dive + import          | 2 dives; SHA-256, thumbnail, filmstrip and 720p proxy generated                                                                                                          |
| 4 Metadata                 | 1920×1080, recording time from the container; no camera GPS (correctly empty); CSV filled duration, max/avg depth, temperature; clock alignment offset 30 s              |
| 5 Play                     | proxy file present (what the webview plays)                                                                                                                              |
| 6–8 Detect, track, markers | 4 + 4 encounters, 175 track keyframes with polygons in dive A, 239 s of model time for 18.8 s of video                                                                   |
| 9–11 Select + identify     | per-rank scores, shown as "Tetraodontiformes (order)" because species (Odonus niger, 0.48) and genus were below threshold; `calibrated: false`                           |
| 12 Biology                 | WoRMS AphiaID 10332, sourced facts; 9 of 10 fields explicitly unknown                                                                                                    |
| 13 Passport                | confirmed sighting added (`USER_CONFIRMED`; the AI proposal kept as `AI_UNVERIFIED`)                                                                                     |
| 14 Reef observation        | animal sighting refused; explicit reclassification; plot P01, entity COR-0001, depth 12.5 m from telemetry                                                               |
| 15 Candidates              | three ranked lists (appearance 66, combined 66, location 100) with component scores, all UNVERIFIED                                                                      |
| 16 Longitudinal            | COR-0001 history: 2027-07-14 and 2028-01-14                                                                                                                              |
| 17 Sync                    | 17 records applied, 0 conflicts, 0 rejected; unselected dive B not uploaded                                                                                              |
| 18–19 Web/mobile data      | API returns the dive and its 4 encounters to the owner; Playwright confirms the web page renders it (`apps/web/e2e/desktop-sync.spec.ts`) and that it is 404 anonymously |
| 20 Original local          | no original upload, no local path on the server, file still on disk                                                                                                      |

Mobile reads the same API endpoints (verified by the mobile agent with a real token) but was not
run on a device against this dive.

## Bugs found and fixed by the end-to-end runs

- Confirming an AI identification edited the AI record (state → USER_CONFIRMED). Now a new user
  identification supersedes it; the AI proposal stays `AI_UNVERIFIED`. The API rejected the old
  behaviour, which is how it was found.
- Animal sightings could be turned into persistent reef entities. Now refused unless the
  encounter is a reef feature; reclassification is an explicit, provenance-recorded action.
- The API returned 500 when a synced record referenced a missing parent; now 422.
- Light-theme teal text failed WCAG AA contrast (3.9:1); now `#22736f` (≈5.4:1) on web and desktop.
- Found while building pull/merge (each now covered by a live or integration test):
  - The desktop never advanced its pull cursor (the API sends it as a string), so every sync
    re-pulled the whole feed.
  - Organization reviewers got 403 when reviewing another user's encounter or observation (the
    state change went through the owner-only update path).
  - Reviews entered the change feed under the reviewer only, so the reviewed record's owner never
    received them; identification reviews skipped the feed entirely.
  - Synced encounters were always `PRIVATE`, whatever the dive's visibility.
  - Records could be attached to any organization; the API now requires membership.

## Not verified / known limitations

- **Player additions (2026-12-20)**: "Clear water" view (per-channel level stretch measured
  on the filmstrip, gain ≤ 3, applied as an SVG filter on the `<video>`, display only, key
  `c`); draw a box (`b`) and save it for one frame or track it with a chosen category;
  ⌥-click asks for a category; timestamped notes (`t`) with timeline pins; labels on the video
  for all outlines or only the selected / hovered one. Unit-tested (Rust, vitest) and the
  filter was checked in a WKWebView on a still image; WebKit snapshots cannot capture video,
  so the filter on the playing video and the new UI have not been watched in the app. Notes do
  not sync.

- **Re-runs no longer repeat encounters (2026-12-25)**: found by using the app. Re-running the
  bannerfish clip listed a confirmed coral twice and left an encounter with no outline. Now a new
  encounter that matches a kept one is left out, and so is one whose outline is hidden because
  others already outline the same animals (`src/rerun.rs`). On the library's four runs of the
  clip, the seed detection paired all 20 encounters between every two runs. Outline overlap, the
  fallback, gave 118 right pairs, 0 wrong and 122 undecided (a duplicate may then remain).
  Replaying the real re-run on a copy of the library added 17 of 20 encounters: without the coral
  copy and two empty duplicates. Known limits: a kept encounter keeps its old outline, and a
  rejected encounter stays rejected instead of being offered again.

- **Look-alike names (2026-12-20, ADR 0018)**: after confirming or correcting a name, the
  inspector lists unreviewed encounters of the same video that look alike, with a checkbox
  each. The match is cosine ≥ 0.8 on the stored DINOv2 track embeddings. Applying a name
  records it as the person's own confirmation, with the source encounter. Rust tests cover
  the `.npy` reader, the filters and the recorded history. On the library's real bannerfish
  run, naming one bannerfish offered 10 encounters, all bannerfish, and none of the 7 others;
  one partly hidden bannerfish (0.61) was missed. The panel was rendered with the app's CSS in
  WebKit but not clicked through in the running app. Training-free reference examples in the
  classifier were measured and not shipped (small gain, more wrong names on unconfirmed
  look-alikes).

- **No manual UI walk-through.** The desktop app was launched (`tauri dev`) but not clicked
  through; the e2e test calls the same Rust functions the commands call. Web is verified by
  Playwright; mobile by Jest and API checks, not on a simulator or device.
- **Coral detection** on real footage was not demonstrated: the available CC clips show fish
  over reef, and OWLv2 returned fish only. Coral prompts and the reef pipeline work, but no
  coral clip was tested.
- **Track geometry** syncs as downsampled keyframes (≈10/s, polygons ≤ 64 vertices; masks stay
  local). Verified in the e2e run (40–45 keyframes per real track on the server) and by mobile
  unit tests; the mobile overlay was not watched on a device. The web has no video player.
- **Google Drive** is implemented and tested against a fake Drive server only (no OAuth client).
- **CUDA** code paths were not run (no NVIDIA hardware).
- **GPMF positive path**: no real GoPro file with telemetry was available.
- **Release packaging** (ADR 0015): `pnpm build:desktop-app` builds an unsigned
  `ReefChronicle.app` (51 MB) and DMG (22 MB) carrying a `uv` sidecar and the worker wheel.
  Verified: setup using the built app's own `uv` and resources (base install plus health check),
  the hash-pinned ML runtime install (`import torch`), and the release app launching against a
  fresh library. Not verified: clicking **Set up** in the running release app, code signing and
  notarization, Windows/Linux bundles, CUDA wheels.
- Pulled changes are merged (others' reviews appended; server edits to own records
  fast-forwarded when nothing local is pending; others' reef entities shown read-only). Others'
  reef entities are not editable on the desktop. Sync does not delete remote data when a dive is
  unselected.
- SAM 2 tracking speed: about 15 GPU-seconds per tracked second per encounter at 480 px on M5.
- **Tracked outlines** (2026-12-20). The backward pass used to put the seed box on the first
  frame of the range, seconds before the seed, so most tracks were wrong for their first
  seconds; trackers now run backward from the seed (`reverse`). Tracks start at the first
  detection and use every detection as a checkpoint (restart where the outline disagrees,
  hide what still disagrees, ignore detections of implausible size). Masks are smoothed before
  tracing and the desktop blends outlines between keyframes and draws them as curves. On the
  13 s bannerfish clip (20 tracks), outlines matching no detection fell from 26% to 5%;
  tracking time rose from 683 s to 976 s. Then: when the outline disagrees with an
  encounter's detection but matches another detection of the category, the tracker is trusted
  (grouping had chained a neighbour); second outlines of an already outlined animal are hidden;
  reef features track at 2 fps. Same clip: tracking 976 s → 633 s, restarts 43 → 22, double
  outlines 94 → 0, wrong outlines 10 → 11, detected fish with an outline 72% → 69% (coral 85%
  both). Fish at 3 fps took 400 s but outlined only 64% of fish, so fish stay at 5 fps.
  Known gap: a neighbour chained into an encounter is not tracked separately when every track
  slot is used.
- **Larger trackers** (2026-12-20). SAM 2.1 small and base-plus are in the model catalogue and
  the largest installed one tracks (tiny remains the fallback and the segmenter). Same clip:
  wrong outlines 11 → 8 (small) and 7 (base-plus), fish covered 69% → 71%, big size jumps
  8.0% → 7.3% and 6.2%, tracking 633 s → 753 s and 932 s; tiny's stray open-water outline is
  gone. Tracking at 720 px or detecting at 2 fps did not help (docs/ai/models.md).
- BioCLIP rarely reaches species level on small crops (identifications stay at order/family).
  BioCLIP 2 (`bioclip-2`, the default since ADR 0016, 1.6 GB) named the recorded triggerfish on the two largest
  crops of the real clip where BioCLIP said _Mola mola_. On 261 labelled coral photos
  (`scripts/coral_eval`, two disjoint rounds that agree, docs/ai/models.md) its displayed
  specific names were right 67% of the time against BioCLIP's 32%, falling to 40% against 12% at
  video-crop size (64 px). This was
  measured on photos only; coral video is still untested.
- **Possible-bleaching suggestions** (ADR 0017): a linear probe on BioCLIP 2 features, hard
  corals only. On 51 bleached and 256 healthy photos (grouped cross-validation) it caught 71% of
  bleached corals and flagged 8% of healthy ones at video-crop size. Labels are by eye, not
  expert-verified, and it has not been tested on coral video. Suggestions stay `AI_UNVERIFIED`
  and are applied to an observation only by the user.
- The web shows dive times in the viewer's time zone, not the dive's recorded time zone.
- The e2e runs leave demo dives owned by `dev-diver` in the dev database (`pnpm infra:reset` clears them).
- Web: review queue spans all visible organizations; bucket list has no taxon picker; OSM tiles
  are fetched live; logout does not end the issuer session.
- Mobile: native map, Android auth redirect and video need a development build.

## Blockers needing the owner

- Google OAuth "Desktop app" client ID/secret to verify Drive import against Google
  (`docs/setup/google-drive.md`).
- A production OIDC issuer and S3 bucket for any deployment (not requested; nothing deployed).
- Underwater footage with coral (ideally the same colonies on two dates) and, for research, an
  independently established ground truth.

## Architectural decisions

ADRs 0001–0017 in `docs/adr/` (0015 packaged worker, 0016 BioCLIP 2 default, 0017 bleaching
probe). Added this session: 0011 dev OIDC issuer, 0012 desktop SQLite in
the Rust host, 0013 offline-first sync, 0014 default model adapters. Other notes:

- Worker venv: always `uv run --no-sync` once the `ml` extra is installed (plain `uv run`
  uninstalls it). The desktop host does this automatically.
- Mock (demonstration) results are flagged at every layer and never sync.
- Identifications, reviews, provenance and match decisions are append-only.
- Telemetry: `telemetry_t = video_t + offset_s`; camera GPMF offset 0; dive computers aligned by
  clock, adjustable.

## Exact next steps

1. Manual pass through the desktop UI with real dive footage (import, analysis, review,
   passport, reef observation, sync), fixing any UX issues found.
2. Obtain coral footage (two dates, same plot) and verify coral detection prompts; tune
   `detection_threshold` and categories if needed.
   Re-check the classifiers on real coral video crops (`scripts/coral_eval`, `pnpm validate`);
   BioCLIP 2 became the default on photo evidence only (ADR 0016).
3. Click through **Settings → AI worker → Set up** in the release app; add code signing and
   notarization before distributing.
4. Run the mobile app on iOS/Android development builds against the API.
