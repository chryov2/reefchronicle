# 0010. Provenance and verification as first-class data

- Status: Accepted
- Date: 2026-11-16

## Context

ReefChronicle's data feeds conservation and research. AI identifications and cross-dive
matches are probabilistic. Divers, community members and experts will confirm, correct or
reject them over time. Silent overwrites would destroy scientific credibility.

## Decision

- Every AI-derived or user-entered scientific claim has a **verification state**:
  `AI_UNVERIFIED`, `USER_CONFIRMED`, `COMMUNITY_REVIEWED`, `EXPERT_VERIFIED`, `REJECTED`
  (`VERIFICATION_STATES` in `@reefchronicle/shared-types`). AI output starts as
  `AI_UNVERIFIED` and is never promoted implicitly.
- **History is append-only:** edits, reviews and state changes are new records with actor,
  role, timestamp and rationale. Current state is derived, and earlier states stay queryable.
- **Provenance is mandatory** on derived observations: source video and frame/timestamp,
  diver/user, model family, exact model/checkpoint/version and parameters, confidence (overall
  and components), generation date, and the source of manually entered information.
- **Uncertainty is explicit:** identifications keep per-rank confidence. The UI shows the most
  specific rank that meets the threshold (for example "Acropora sp."). Matches are ranked
  candidate lists with component scores.
- Biological facts come from provider-backed sources (WoRMS, OBIS, ...) with source
  attribution. Unknown values are `UNKNOWN`, never invented.
- Unverified results may be explored, but must be visibly labeled.

## Consequences

- Schemas (Phase 1+) need claim/review tables rather than mutable "species" columns.
- Storage grows with history. This is acceptable for metadata volumes.
- Sync merges histories instead of overwriting (see [sync.md](../architecture/sync.md)).

## Alternatives considered

- **Mutable records with an audit log on the side:** audit logs get out of sync and are rarely
  queried by product features. History must be the primary model.
