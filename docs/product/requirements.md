# ReefChronicle product requirements (MVP)

This is the authoritative product brief for the MVP, recorded verbatim from the project owner so
that every development session and subagent works from the same source. Architecture decisions
derived from it live in `docs/architecture/*` and `docs/adr/*`; progress lives in
`DEVELOPMENT_PROGRESS.md`.

## Product mission

ReefChronicle is a local-first marine video analysis, recreational diving, citizen science, and
coral conservation platform. It connects recreational divers, professional divers, divemasters,
dive shops and operators, conservation organizations, marine scientists, researchers and expert
reviewers.

The product must provide immediate personal value to divers while allowing their underwater
imagery to contribute to long-term reef monitoring.

Core workflow:

1. A diver imports underwater video.
2. The desktop application extracts available metadata.
3. Local AI detects marine animals, coral, and other underwater objects.
4. AI segments and tracks those objects throughout the video.
5. AI proposes common names, genus, and species.
6. The application generates an interactive video timeline.
7. The diver can click a sighting and watch the highlighted animal or coral.
8. Biological information is retrieved from credible sources.
9. The diver assigns footage to a reef site and monitoring plot.
10. AI proposes matches to previously recorded coral colonies using location context and visual
    appearance.
11. Observations can optionally synchronize to the shared conservation platform.
12. Web and mobile users can explore shared dives, marine-life sightings, and reef histories.

Divers come for the recreational experience; conservation contributions are a natural extension.

## Non-negotiable technology stack

- Desktop: Svelte 5, SvelteKit 2 (Tauri-compatible config), TypeScript, Tauri 2, Rust host,
  SQLite, Python AI worker, FFmpeg/ffprobe, Canvas/WebGL where appropriate. The desktop is the
  primary video-processing workstation.
- Web: Svelte 5, SvelteKit 2, TypeScript, Tailwind CSS, daisyUI where appropriate.
- Mobile: React Native, Expo, TypeScript, iOS and Android, React Native Skia if needed.
- Backend: Go modular monolith, REST, OpenAPI, PostgreSQL + PostGIS, pgx, S3-compatible object
  storage, OAuth2/OIDC, Docker Compose.
- Local AI worker: Python, PyTorch, OpenCV, FFmpeg, NumPy, Grounding DINO or suitable
  alternative, SAM 2 or suitable alternative, visual embedding models, marine-specific
  classification models where available. All AI components behind interchangeable adapters.
- Stable, compatible dependency versions; preserve the monorepo. No unnecessary microservices,
  Kubernetes or infrastructure complexity.

## Local-first architecture

Heavy video processing and AI inference MUST occur locally on the desktop. The shared backend
must never perform heavy AI inference or video analysis.

Desktop: ingestion, metadata extraction, proxy generation, detection, segmentation, tracking,
taxonomic identification, embeddings, cross-dive matching, local storage, review/correction,
synchronization.

Cloud: authentication, organizations, memberships, permissions, dive metadata, conservation
projects, reef sites, monitoring plots, observations, taxonomy caching, shared media,
synchronization, public presentation.

Original full-resolution video remains local by default. Only explicitly selected media and
derived information may synchronize. Mobile must never import or process full dive videos in V1.

## Desktop media library

Support MP4, MOV, GoPro footage, local filesystem import and Google Drive import (download to the
local computer before processing; if Google OAuth credentials are unavailable, implement and
test the integration boundary, document setup, continue with local import).

Imported files: retain original file references, do not duplicate large files automatically,
SHA-256 fingerprints, duplicate detection, ffprobe metadata, thumbnails, lower-resolution
playback proxies, relinking missing source files, SQLite records, originals never modified.
Multiple video files per dive. Multi-gigabyte files without loading whole files into memory.

## Dive logging and telemetry

Dive log fields: dive number, date and time, timezone, dive site, approximate surface GPS,
duration, maximum depth, average depth, depth profile, temperature, visibility, current, buddies,
divemaster, dive operator, equipment, notes, photos and videos, marine-life sightings. All
entered manually if needed. Automatically extract camera metadata including GoPro GPMF where
supported. Never assume every camera records GPS, depth or temperature. Dive-computer imports:
FIT, UDDF, CSV. Timestamp alignment between video and telemetry with manual offset adjustment.
Show synchronized depth and temperature during playback. Preserve provenance of each field.

## Local Python AI processing

Persistent local Python worker controlled by Tauri using the versioned JSONL protocol. Supports
job creation, progress, cancellation, retries, checkpointing, resumable processing, structured
errors, hardware detection (CUDA, Apple MPS, CPU fallback) and model management. Optimize for
Apple Silicon while retaining CUDA compatibility. No raw frames through the JS frontend; use
FFmpeg/Python directly on video files. Interfaces: Detector, Segmenter, Tracker,
TaxonomyClassifier, EmbeddingExtractor, ReIdentifier. Mock adapters for automated tests, real
adapters for processing. Mock outputs always clearly identified as demonstration data.
Documented model sources and compatible licenses; no unbounded downloads or paid model APIs.

## Marine object detection

Detect turtles, sharks, rays, fish, octopuses, jellyfish, crustaceans, nudibranchs, hard coral,
soft coral, branching coral, massive coral, plate coral, sea fans, anemones, algae, restoration
structures, marine debris, divers. Open-vocabulary detector initially; user-configurable
categories; efficient frame sampling; group detections into encounters; user corrections and
manually initiated detections.

## Segmentation and tracking

SAM 2 or equivalent to segment and track detected objects. Both automatically detected and
manually selected objects (click → mask → track through the interval). Store segmentation
separately from video (compressed masks, polygons or RLE). Never render overlays into source
video. Track in manageable chunks without unbounded GPU memory. Handle occlusion, objects leaving
the frame and uncertain tracking.

## Interactive video player

Play/pause, seeking, playback speed, frame stepping, fullscreen, timeline, encounter markers,
depth profile, temperature profile, object filters, segmentation overlays, confidence indicators,
selected-object information panel. Selecting an encounter jumps to it, highlights the object,
follows its outline, displays identification and confidence and biological information, and
allows correction. Overlay modes: outline, translucent fill, spotlight, bounding box, none.
Accurate sync during playback, seeking, resizing and fullscreen. Presentation timestamps, not
constant frame-rate assumptions. Responsive encounter list with thumbnails.

## Species identification

Detection, segmentation, tracking and taxonomy are separate operations. Per organism: common
name, scientific name, kingdom…species, alternatives, confidence, verification status.
Marine-specific models where available. Multiple representative frames per track. Never force
species level (display "Acropora sp." when only genus is confident). Never present uncalibrated
similarity scores as validated probabilities. Users confirm, reject or correct.

## Biological knowledge

Integrate WoRMS, OBIS and other credible sources where permitted. Show common names, scientific
names, description, distribution, habitat, depth range, lifespan, diet, behavior, ecological
importance, conservation status, interesting facts. Every fact retains its source. Unknown is
shown as unknown. Never invent biology. Cache results. Respect licensing, limits, attribution.

## Marine Life Passport

Per-diver species collection: observed species/genera, first and most recent sighting, encounter
and dive counts, locations, representative photos, video links, identification status, bucket
list. Revisit every encounter. Distinguish AI-unverified from reviewed identifications.

## Conservation organizations

Organization accounts (conservation organizations, research institutions, dive shops, dive
operators). Roles: organization administrator, professional diver, researcher, reviewer,
contributor, ordinary member. Hierarchy: Organization → Conservation Project → Dive Site →
Monitoring Plot → Survey → Observation → Persistent Reef Entity.

## Reef localization and persistent identities

V1 localization: selected dive site, approximate surface GPS, manually selected monitoring plot,
depth range, manually identified landmarks, visual appearance. Surface GPS is not underwater
positioning. Distinguish Video Track, Animal Sighting and Persistent Reef Entity (coral colony,
coral patch, restoration colony, restoration structure, stable reef landmark). Each persistent
entity: immutable UUID plus readable identifier (COR-0027). Store reference images and
observations by date. Never assume animals on separate dives are the same individual.

## Cross-dive coral matching

Candidate matching combining plot compatibility, location context, depth compatibility, visual
embeddings, shape similarity, taxonomy compatibility and landmarks. Ranked candidates with
component scores and an overall score, status UNVERIFIED by default. Never auto-merge. Users
confirm, reject, select another candidate, create a new entity or leave unverified. Unverified
matches remain browsable. Expert confirmation optional but distinguishable.

## Longitudinal reef history

Per entity: side-by-side photos and videos, chronological observations, overlays, condition
notes, taxonomy history, match confidence, reviewer comments. Record apparent growth, possible
bleaching, fragmentation, partial mortality, possible loss, restoration activity. No quantitative
growth claims from uncalibrated imagery. Missing from a video ≠ dead. Distinguish coverage from
condition.

## Citizen-science contributions

Offer contribution when a dive may overlap a project plot ("Your dive may contain observations
from Monitoring Plot P03. Would you like to contribute?"). Explicit consent. Organization review.
Show contributors how observations were used. Impact metrics: contributed dives, contributed
observations, plots documented, repeat observations, reviewed observations, observations used by
partners. No inflated impact claims.

## Shared Go backend

Entities: users, organizations, memberships, dives, dive sites, media assets, telemetry streams,
video tracks, taxa, taxonomic identifications, biological facts, conservation projects,
monitoring plots, surveys, observations, persistent reef entities, match proposals, reviews,
provenance events, visibility policies, synchronization records. Migrations, REST, OpenAPI,
generated TS clients, validation, authentication, authorization, pagination, filtering,
health/readiness, structured logging, rate limiting. Provider-neutral OAuth2/OIDC with a
functional local development authentication environment; no dev bypasses in production.

## Synchronization and privacy

Offline desktop. Local-first writes, sync queue, retries, idempotency, entity versioning,
conflict detection, explicit scientific-data conflict resolution, selective media sync.
Visibility: Private, Organization only, Research only, Public with approximate location, Public.
Protect sensitive reef coordinates. Server-side permissions. Originals never upload
automatically. Signed object-storage URLs. Full provenance (model versions, source frames,
timestamps, confidence, edits, review history).

## Web application

Landing page, authentication, profiles, dive library, shared interactive dive pages, species
explorer, dive-site map, reef explorer, conservation projects, organization dashboards,
persistent coral histories, observation review, before/after comparisons, impact dashboard,
organization-controlled fundraising links (external donation systems; no payment processing).

## Mobile companion

Authentication, dive log, statistics, species passport, bucket list, site discovery, marine-life
information, synchronized videos/clips, interactive overlays, reef histories, project browsing,
basic dive metadata editing, sharing, offline caching. Consumes the shared backend only.

## UI/UX

Professional, modern, ocean-inspired: deep navy, ocean blue, muted teal, seafoam accents,
restrained coral highlights, clean typography, accessible contrast, consistent spacing,
responsive layouts, light and dark themes. Desktop resembles a media-analysis workstation: left
panel (library, projects, sites, passport), center (player, overlays, controls), bottom
(timeline, encounters, depth/temperature), right panel (organism, taxonomy, biology, confidence,
match candidates, observation details). Complete empty, loading, processing, success and error
states. No placeholder dashboards or nonfunctional buttons.

## Development phases

0 foundation · 1 SQLite, media library, ingestion, playback · 2 camera metadata, dive log,
telemetry · 3 worker lifecycle, jobs, adapters · 4 real detection, segmentation, tracking ·
5 interactive player and timeline · 6 taxonomy and biology · 7 passport · 8 projects, sites,
plots, entities · 9 cross-dive matching and comparisons · 10 Go backend, auth, PostGIS, storage ·
11 sync, privacy, permissions, provenance · 12 web · 13 mobile · 14 integration, performance,
accessibility, security · 15 docs, demo dataset, scientific validation tools.

## Testing

Vitest, Playwright, Rust tests, pytest, Go tests, React Native tests. Small legal fixtures. No
multi-gigabyte model downloads in CI. Real inference tested separately on local hardware. Test
ingestion, duplicate detection, seeking, overlay sync, tracking, cancellation, recovery after
interruption, migrations, API permissions, sync conflicts, sensitive location protection,
identification corrections, coral matching, mobile data access. Never report a test as passed
unless it actually ran successfully.

## Scientific validation

Research evaluation module (high-school capstone grade) comparing Method A (appearance only),
Method B (location/plot only), Method C (combined). Metrics: top-1 and top-3 accuracy, precision,
recall, false matches, missed matches, processing time, human review time. Independent ground
truth; split by dive/survey, not adjacent frames. No fabricated results. CSV export and charts.
Research question: does combining local reef position and visual appearance improve long-term
coral re-identification compared with visual appearance alone?

## Future (do not implement)

Visual SLAM, COLMAP, local XYZ reef coordinates, 3D models, acoustic positioning, DVL, automated
change detection, calibrated growth measurement, custom model training, highlight reels, direct
camera and Bluetooth dive-computer integration. Keep architecture compatible.

## Definition of completion

Launch desktop → create dive → import video → extract metadata → play → real local detection →
segment and track → encounter markers → select encounter → highlight during playback → taxonomy
with uncertainty → sourced biology → add to passport → assign coral observation to plot →
candidate matches → longitudinal comparison → sync selected information → view on web → view on
mobile → confirm original video remains local. No mock results substituted when claiming
completion; blocked features are identified as incomplete.
