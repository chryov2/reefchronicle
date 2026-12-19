# 0005. PostgreSQL + PostGIS

- Status: Accepted
- Date: 2026-11-16

## Context

Data is relational (users, organizations, projects, dives, observations, reviews), spatial
(sites, plots, approximate and precise locations, generalization for privacy), and
append-heavy (provenance and review history).

## Decision

- **PostgreSQL** with **PostGIS** as the system of record. Local dev uses
  `postgis/postgis:18-3.7` (PostgreSQL 18, PostGIS 3.7). The image enables the `postgis`
  extension in the default database.
- Access from Go via **pgx** (no ORM). SQL is explicit and reviewed.
- The schema and migration tool are **deferred to Phase 1**. Candidates: goose, tern or Atlas.
  The choice must support plain-SQL migrations, run in CI and be provider-neutral.
- Production uses any managed or self-hosted PostgreSQL that offers PostGIS. No
  vendor-specific extensions are required.

## Consequences

- Spatial queries, location generalization and plot membership happen in the database.
- PostGIS availability constrains hosting choices slightly (widely available).
- Future local reef XYZ coordinates or other non-geographic frames need their own typed columns
  and must not be squeezed into geographic types.

## Alternatives considered

- **Document stores:** weak relational integrity for review/provenance chains.
- **Spatial support bolted on outside the DB:** duplicated logic and weaker privacy guarantees.
