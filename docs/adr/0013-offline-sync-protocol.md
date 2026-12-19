# 0013. Offline-first sync: selected dives, idempotent outbox, explicit conflicts

- Status: Accepted
- Date: 2026-12-19

## Context

Divers work offline on boats for days. Scientific records must never be overwritten silently,
original video must never upload automatically, and demonstration (mock) results must never be
mistaken for real observations.

## Decision

- **Selection:** nothing syncs unless the diver selects the dive. Everything that hangs off a
  selected dive (media metadata, telemetry at 0.5 Hz without GPS fixes, real encounters, tracks,
  identification history, reviews) is eligible; mock results and duplicate media are not.
- **Outbox by diff:** at sync time the host builds each record's server payload (only fields the
  server accepts; never file paths) and compares its hash with the last acknowledged one. A
  change keeps its `change_id` across retries, so pushes are idempotent.
- **Versions:** `base_version` is the last server version the desktop saw. A mismatch returns
  `conflict` with the server's record. Conflicts wait for the user: _keep mine_ re-sends with a
  new change id on top of the server version; _keep server_ copies dive fields locally with
  provenance `SYNC` and accepts the cached state of scientific records. No last-write-wins.
- **Order:** parents before children (dive, media, telemetry, encounter, track,
  identification, review). Foreign-key failures are rejected as 422, not 500.
- **Media:** thumbnails upload only when the diver ticked "allow thumbnail to sync" for that file,
  through pre-signed URLs and an explicit consent record. Originals need a separate per-item
  consent that the desktop UI does not offer in V1.
- **Auth:** OAuth2/OIDC code + PKCE with a loopback redirect (RFC 8252). Tokens stay in the
  library folder with owner-only permissions.

## Consequences

- Unselecting a dive stops future uploads but does not delete server data.
- The pull feed is stored for later use (others' reviews, organization data); merging remote
  edits into local records beyond conflict resolution is future work.

## Alternatives considered

- CRDTs: unnecessary for single-owner records and opaque for scientific review.
- Intercepting every write into an outbox: more invasive and easy to miss a write path.
