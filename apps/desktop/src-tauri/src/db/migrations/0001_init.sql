-- Phase 1: local library foundation. Field names follow docs/architecture/domain-model.md.

CREATE TABLE settings (
    key        TEXT PRIMARY KEY,
    value      TEXT NOT NULL,
    updated_at TEXT NOT NULL
);

CREATE TABLE dives (
    id                 TEXT PRIMARY KEY,
    owner_user_id      TEXT,
    dive_number        INTEGER,
    started_at         TEXT,
    timezone           TEXT,
    site_id            TEXT,
    site_name          TEXT,
    surface_latitude   REAL,
    surface_longitude  REAL,
    location_source    TEXT,
    duration_s         REAL,
    max_depth_m        REAL,
    avg_depth_m        REAL,
    water_temp_c       REAL,
    visibility_m       REAL,
    current            TEXT,
    buddies            TEXT NOT NULL DEFAULT '[]',
    divemaster         TEXT,
    operator_name      TEXT,
    operator_org_id    TEXT,
    equipment          TEXT NOT NULL DEFAULT '[]',
    notes              TEXT,
    visibility         TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    version            INTEGER NOT NULL DEFAULT 1,
    deleted_at         TEXT
);
CREATE INDEX dives_started_at ON dives(started_at);

CREATE TABLE dive_field_provenance (
    dive_id     TEXT NOT NULL REFERENCES dives(id) ON DELETE CASCADE,
    field       TEXT NOT NULL,
    source      TEXT NOT NULL,
    source_ref  TEXT,
    recorded_at TEXT NOT NULL,
    PRIMARY KEY (dive_id, field)
);

CREATE TABLE media_assets (
    id                TEXT PRIMARY KEY,
    owner_user_id     TEXT,
    dive_id           TEXT REFERENCES dives(id) ON DELETE SET NULL,
    kind              TEXT NOT NULL,
    sha256            TEXT,
    file_name         TEXT NOT NULL,
    file_size_bytes   INTEGER NOT NULL,
    container         TEXT,
    video_codec       TEXT,
    audio_codec       TEXT,
    width             INTEGER,
    height            INTEGER,
    fps_num           INTEGER,
    fps_den           INTEGER,
    duration_s        REAL,
    recorded_at       TEXT,
    camera_make       TEXT,
    camera_model      TEXT,
    has_gpmf          INTEGER NOT NULL DEFAULT 0,
    gps_latitude      REAL,
    gps_longitude     REAL,
    source            TEXT NOT NULL DEFAULT 'LOCAL_FILE',
    source_ref        TEXT,
    visibility        TEXT NOT NULL DEFAULT 'PRIVATE',
    share_thumbnail   INTEGER NOT NULL DEFAULT 0,
    share_clips       INTEGER NOT NULL DEFAULT 0,
    original_path     TEXT NOT NULL,
    file_status       TEXT NOT NULL DEFAULT 'OK',
    import_status     TEXT NOT NULL DEFAULT 'IMPORTING',
    duplicate_of      TEXT,
    thumbnail_path    TEXT,
    filmstrip_path    TEXT,
    proxy_path        TEXT,
    proxy_status      TEXT NOT NULL DEFAULT 'PENDING',
    probe_json        TEXT,
    imported_at       TEXT NOT NULL,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    version           INTEGER NOT NULL DEFAULT 1,
    deleted_at        TEXT
);
CREATE INDEX media_assets_sha256 ON media_assets(sha256);
CREATE INDEX media_assets_dive ON media_assets(dive_id);
CREATE INDEX media_assets_path ON media_assets(original_path);

CREATE TABLE jobs (
    id           TEXT PRIMARY KEY,
    kind         TEXT NOT NULL,
    subject_type TEXT,
    subject_id   TEXT,
    status       TEXT NOT NULL,
    stage        TEXT,
    progress     REAL NOT NULL DEFAULT 0,
    message      TEXT,
    params       TEXT NOT NULL DEFAULT '{}',
    result       TEXT,
    error        TEXT,
    attempts     INTEGER NOT NULL DEFAULT 0,
    created_at   TEXT NOT NULL,
    started_at   TEXT,
    finished_at  TEXT,
    updated_at   TEXT NOT NULL
);
CREATE INDEX jobs_status ON jobs(status);
CREATE INDEX jobs_subject ON jobs(subject_type, subject_id);

CREATE TABLE provenance_events (
    id                    TEXT PRIMARY KEY,
    subject_type          TEXT NOT NULL,
    subject_id            TEXT NOT NULL,
    event_type            TEXT NOT NULL,
    actor_type            TEXT NOT NULL,
    actor_id              TEXT,
    model_family          TEXT,
    model_version         TEXT,
    parameters            TEXT,
    source_media_asset_id TEXT,
    source_time_s         REAL,
    source_frame_index    INTEGER,
    confidence            REAL,
    details               TEXT,
    created_at            TEXT NOT NULL
);
CREATE INDEX provenance_subject ON provenance_events(subject_type, subject_id);
