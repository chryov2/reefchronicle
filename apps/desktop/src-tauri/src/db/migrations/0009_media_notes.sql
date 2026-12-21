-- Timestamped notes a person writes on a video. Edits and deletions are recorded in
-- provenance_events (with the previous text); rows are soft-deleted.
CREATE TABLE media_notes (
    id              TEXT PRIMARY KEY,
    media_asset_id  TEXT NOT NULL REFERENCES media_assets(id) ON DELETE CASCADE,
    t_s             REAL NOT NULL,
    text            TEXT NOT NULL,
    created_at      TEXT NOT NULL,
    updated_at      TEXT NOT NULL,
    version         INTEGER NOT NULL DEFAULT 1,
    deleted_at      TEXT
);
CREATE INDEX media_notes_media ON media_notes(media_asset_id, t_s);
