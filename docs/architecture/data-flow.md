# Data flow

Status: **design intent**. Phase 0 implements only the health paths (desktop → worker, clients
→ API `/health`).

## Data classes

| Class                 | Examples                                                                                                         | Where it lives                                                      | Leaves the desktop?                                                               |
| --------------------- | ---------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------- | --------------------------------------------------------------------------------- |
| Original media        | Full-resolution MP4/MOV/GoPro/Insta360 files                                                                     | Diver's disk (referenced in place or copied into the local library) | **No**, unless the user explicitly uploads it                                     |
| Derived artifacts     | Proxy videos, extracted frames, masks, embeddings, track data                                                    | Local workspace on the desktop                                      | No by default. Selected thumbnails, images or clips only with explicit permission |
| Derived metadata      | Dives, Video Tracks, Animal Sightings, reef observations, identifications, match candidates, provenance, reviews | Local DB (SQLite, planned); synced to PostgreSQL                    | Yes. This is what sync is for                                                     |
| Shared/public content | Published dive pages, reef histories                                                                             | API + object storage                                                | Served to web/mobile according to visibility                                      |
| Reference data        | Taxonomy (WoRMS/OBIS-backed), site/plot definitions                                                              | API cache, mirrored locally for offline use                         | Downloaded                                                                        |

## Desktop pipeline (planned)

```
1. Import      user selects local files (or a Google Drive download already on disk)
               └─ Rust host records file path, hash, size; ffprobe extracts container metadata
2. Describe    dive metadata: manual entry, video metadata, dive-computer import (FIT/UDDF/CSV)
               └─ every field keeps its source; GPS/depth are optional
3. Process     Rust host sends job requests to the Python worker (NDJSON, file paths only)
               └─ worker reads video directly from disk, writes artifacts to the workspace,
                  returns paths + structured results (detections, tracks, identifications)
4. Review      Svelte UI shows results with confidence and verification state
               └─ user confirmations/edits are appended as new records, never overwrites
5. Match       candidate Persistent Reef Entities ranked with component scores
               └─ result stays UNVERIFIED until reviewed; exploration is allowed
6. Sync        derived metadata pushed to the API when online (see sync.md)
               └─ media uploads only on explicit user action
```

## Boundaries and what crosses them

| Boundary             | Transport                | Payload                                                                                 | Never                                                      |
| -------------------- | ------------------------ | --------------------------------------------------------------------------------------- | ---------------------------------------------------------- |
| Svelte ↔ Rust        | Tauri IPC                | Small JSON commands/results; media displayed via the `asset:` protocol from local paths | Raw frames, video bytes, base64 images                     |
| Rust ↔ Python        | NDJSON over stdin/stdout | Control messages; file paths to inputs/outputs                                          | Binary data on stdout                                      |
| Desktop ↔ API        | HTTPS + JSON (OpenAPI)   | Derived metadata, review actions; media only with consent                               | Original video by default                                  |
| Web/Mobile ↔ API     | HTTPS + JSON (OpenAPI)   | Read/write within the caller's authorization                                            | Data beyond the caller's visibility (enforced server-side) |
| API ↔ Object storage | S3 API                   | Consented thumbnails/clips/images, public assets                                        | Provider-specific features that block portability          |
