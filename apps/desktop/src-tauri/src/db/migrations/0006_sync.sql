-- Phase 11: offline-first synchronization with the shared backend.

-- Dives the user explicitly chose to share. Nothing syncs unless it hangs off a selected dive.
CREATE TABLE sync_selection (
    entity_type TEXT NOT NULL,
    entity_id   TEXT NOT NULL,
    selected_at TEXT NOT NULL,
    PRIMARY KEY (entity_type, entity_id)
);

-- Last state known to be on the server, per entity.
CREATE TABLE sync_records (
    entity_type     TEXT NOT NULL,
    entity_id       TEXT NOT NULL,
    remote_version  INTEGER NOT NULL DEFAULT 0,
    payload_hash    TEXT,
    last_synced_at  TEXT,
    PRIMARY KEY (entity_type, entity_id)
);

-- Pending changes. `id` is the change_id sent to the server, so retries are idempotent.
CREATE TABLE sync_outbox (
    id            TEXT PRIMARY KEY,
    seq           INTEGER NOT NULL,
    entity_type   TEXT NOT NULL,
    entity_id     TEXT NOT NULL,
    operation     TEXT NOT NULL DEFAULT 'UPSERT',
    base_version  INTEGER NOT NULL,
    payload       TEXT NOT NULL,
    payload_hash  TEXT NOT NULL,
    status        TEXT NOT NULL DEFAULT 'PENDING',   -- PENDING | CONFLICT | FAILED
    attempts      INTEGER NOT NULL DEFAULT 0,
    last_error    TEXT,
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL
);
CREATE INDEX sync_outbox_status ON sync_outbox(status, seq);
CREATE INDEX sync_outbox_entity ON sync_outbox(entity_type, entity_id);

CREATE TABLE sync_conflicts (
    id              TEXT PRIMARY KEY,
    outbox_id       TEXT NOT NULL,
    entity_type     TEXT NOT NULL,
    entity_id       TEXT NOT NULL,
    local_payload   TEXT NOT NULL,
    remote_payload  TEXT,
    remote_version  INTEGER,
    detected_at     TEXT NOT NULL,
    resolution      TEXT,                          -- KEEP_LOCAL | KEEP_REMOTE
    resolved_at     TEXT
);

-- Records received from the server change feed (others' reviews, org data, entities).
CREATE TABLE remote_records (
    entity_type  TEXT NOT NULL,
    entity_id    TEXT NOT NULL,
    version      INTEGER NOT NULL,
    operation    TEXT NOT NULL,
    payload      TEXT,
    received_at  TEXT NOT NULL,
    PRIMARY KEY (entity_type, entity_id)
);

-- Explicitly consented derivative uploads (thumbnails); originals are never uploaded here.
CREATE TABLE media_uploads (
    media_asset_id  TEXT NOT NULL,
    derivative      TEXT NOT NULL,
    upload_id       TEXT,
    object_key      TEXT,
    file_hash       TEXT,
    consented_at    TEXT NOT NULL,
    uploaded_at     TEXT,
    PRIMARY KEY (media_asset_id, derivative)
);
