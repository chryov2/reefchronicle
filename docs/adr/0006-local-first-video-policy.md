# 0006. Local-first video policy

- Status: Accepted
- Date: 2026-11-16

## Context

Dive videos are large (often many GB per dive), personal, and may show sensitive locations.
Cloud processing would be expensive, slow over typical upload links, and a privacy liability.

## Decision

1. Heavy AI and video processing **never runs in the cloud**: not in the Go API and not in the
   web app.
2. **Original full-resolution video stays on the diver's computer by default.**
3. Uploading original video requires an **explicit user action**, per item.
4. The desktop must work **offline** for import, processing and review.
5. **Derived metadata** may sync to the backend.
6. Selected **thumbnails, images or clips** sync only with **explicit permission**.
7. AI models are accessed through replaceable interfaces (ADR-0003).
8. Svelte never receives raw frames. Python/FFmpeg read video directly from local files.
9. **Mobile V1 never imports or processes full dive videos** (ADR-0008).

## Consequences

- Backend storage and compute stay small. Object storage holds only consented derivatives
  and public assets.
- Processing quality depends on the user's hardware, so the worker must degrade gracefully
  (CPU fallback, proxies).
- Cross-device access to originals is not provided by default, which is intentional.
- API reviewers reject endpoints that accept video for analysis.

## Alternatives considered

- **Cloud processing pipeline:** cost, latency, privacy and offline requirements rule it out.
- **Hybrid opt-in cloud processing:** not planned. Any future proposal needs a new ADR.
