-- Phase 2: dive-computer and camera telemetry, aligned to video time.

CREATE TABLE telemetry_streams (
    id                 TEXT PRIMARY KEY,
    dive_id            TEXT REFERENCES dives(id) ON DELETE SET NULL,
    media_asset_id     TEXT REFERENCES media_assets(id) ON DELETE SET NULL,
    source             TEXT NOT NULL,
    format             TEXT,
    device_make        TEXT,
    device_model       TEXT,
    file_name          TEXT,
    sample_count       INTEGER NOT NULL DEFAULT 0,
    started_at         TEXT,
    duration_s         REAL,
    max_depth_m        REAL,
    avg_depth_m        REAL,
    min_temp_c         REAL,
    max_temp_c         REAL,
    has_depth          INTEGER NOT NULL DEFAULT 0,
    has_temperature    INTEGER NOT NULL DEFAULT 0,
    has_gps            INTEGER NOT NULL DEFAULT 0,
    surface_latitude   REAL,
    surface_longitude  REAL,
    samples_path       TEXT NOT NULL,
    warnings           TEXT NOT NULL DEFAULT '[]',
    summary_json       TEXT,
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    version            INTEGER NOT NULL DEFAULT 1,
    deleted_at         TEXT
);
CREATE INDEX telemetry_streams_dive ON telemetry_streams(dive_id);
CREATE INDEX telemetry_streams_media ON telemetry_streams(media_asset_id);

-- telemetry_t = video_t + offset_s
CREATE TABLE media_telemetry_alignments (
    media_asset_id      TEXT NOT NULL REFERENCES media_assets(id) ON DELETE CASCADE,
    telemetry_stream_id TEXT NOT NULL REFERENCES telemetry_streams(id) ON DELETE CASCADE,
    offset_s            REAL NOT NULL DEFAULT 0,
    method              TEXT NOT NULL,
    set_by_user_id      TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    PRIMARY KEY (media_asset_id, telemetry_stream_id)
);
