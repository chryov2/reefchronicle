# Synchronization

Status: **design intent**. Nothing syncs in Phase 0.

## What syncs

| Direction                             | Data                                                                                                                                               |
| ------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------- |
| Desktop → API                         | Derived metadata: dives, Video Track summaries, Animal Sightings, reef observations, identifications, match candidates, provenance, review actions |
| Desktop → API (explicit consent only) | Selected thumbnails, images, clips. Original video only by explicit per-item upload                                                                |
| API → Desktop                         | Organizations/projects, sites/plots, Persistent Reef Entities relevant to the user, others' review actions, taxonomy cache                         |
| API ↔ Mobile                          | Logbook, species passport, processed/shared dives, notifications. Mobile keeps an offline cache and never uploads full dive video                  |
| API → Web                             | Public/shared content per visibility                                                                                                               |

## Principles

1. **Local-first:** the desktop works fully offline for import, processing and review. Sync is
   opportunistic and resumable.
2. **Append-only scientific history:** reviews, verification changes and edits are new records.
   Sync merges histories; it does not overwrite. Conflicting claims coexist and are resolved
   by review, not last-write-wins.
3. **Client-generated stable IDs:** records created offline get globally unique IDs on the
   desktop, so they never need renumbering after sync.
4. **Server is authoritative for authorization:** visibility and membership are enforced by the
   API. Local copies of others' data are limited to what the user may see.
5. **Media is separate from metadata:** metadata references media by content hash. Media upload
   is a distinct, consented action that goes to S3-compatible storage via the API (for example
   pre-signed URLs).

## Open questions for Phase 1+

- ID scheme (for example UUIDv7) and human-readable entity codes (`COR-0027`) allocation
- Sync protocol shape (change feed with cursors vs. per-resource pagination)
- Schema migration strategy across local SQLite and server PostgreSQL versions
- Handling of edits to records whose visibility changes after sync
