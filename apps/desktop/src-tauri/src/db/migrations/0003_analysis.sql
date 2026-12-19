-- Phase 3–6: local AI analysis results. AI output is a claim: every row starts AI_UNVERIFIED.

CREATE TABLE analysis_runs (
    id               TEXT PRIMARY KEY,
    media_asset_id   TEXT NOT NULL REFERENCES media_assets(id) ON DELETE CASCADE,
    job_id           TEXT,
    kind             TEXT NOT NULL,
    status           TEXT NOT NULL,
    started_at       TEXT,
    finished_at      TEXT,
    model_manifest   TEXT,
    mock             INTEGER NOT NULL DEFAULT 0,
    workspace_dir    TEXT NOT NULL,
    analysis_path    TEXT,
    detection_count  INTEGER NOT NULL DEFAULT 0,
    encounter_count  INTEGER NOT NULL DEFAULT 0,
    settings         TEXT,
    timings          TEXT,
    error            TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL
);
CREATE INDEX analysis_runs_media ON analysis_runs(media_asset_id);

CREATE TABLE encounters (
    id                  TEXT PRIMARY KEY,
    dive_id             TEXT REFERENCES dives(id) ON DELETE SET NULL,
    media_asset_id      TEXT NOT NULL REFERENCES media_assets(id) ON DELETE CASCADE,
    analysis_run_id     TEXT REFERENCES analysis_runs(id) ON DELETE SET NULL,
    kind                TEXT NOT NULL,
    category            TEXT NOT NULL,
    start_s             REAL NOT NULL,
    end_s               REAL NOT NULL,
    confidence          REAL,
    primary_track_id    TEXT,
    thumbnail_path      TEXT,
    seed_box            TEXT,
    notes               TEXT,
    mock                INTEGER NOT NULL DEFAULT 0,
    verification_state  TEXT NOT NULL DEFAULT 'AI_UNVERIFIED',
    visibility          TEXT NOT NULL DEFAULT 'PRIVATE',
    passport_added_at   TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    version             INTEGER NOT NULL DEFAULT 1,
    deleted_at          TEXT
);
CREATE INDEX encounters_media ON encounters(media_asset_id, start_s);
CREATE INDEX encounters_dive ON encounters(dive_id);

CREATE TABLE video_tracks (
    id                 TEXT PRIMARY KEY,
    media_asset_id     TEXT NOT NULL REFERENCES media_assets(id) ON DELETE CASCADE,
    analysis_run_id    TEXT REFERENCES analysis_runs(id) ON DELETE SET NULL,
    encounter_id       TEXT REFERENCES encounters(id) ON DELETE SET NULL,
    category           TEXT NOT NULL,
    start_s            REAL NOT NULL,
    end_s              REAL NOT NULL,
    frame_count        INTEGER NOT NULL DEFAULT 0,
    confidence         REAL,
    tracking_quality   TEXT,
    origin             TEXT NOT NULL DEFAULT 'AUTO',
    geometry_path      TEXT NOT NULL,
    embedding_path     TEXT,
    shape_descriptor   TEXT,
    thumbnail_path     TEXT,
    bbox_first         TEXT,
    provenance         TEXT,
    mock               INTEGER NOT NULL DEFAULT 0,
    verification_state TEXT NOT NULL DEFAULT 'AI_UNVERIFIED',
    created_at         TEXT NOT NULL,
    updated_at         TEXT NOT NULL,
    version            INTEGER NOT NULL DEFAULT 1,
    deleted_at         TEXT
);
CREATE INDEX video_tracks_media ON video_tracks(media_asset_id);
CREATE INDEX video_tracks_encounter ON video_tracks(encounter_id);

CREATE TABLE taxa (
    id                TEXT PRIMARY KEY,
    aphia_id          INTEGER,
    scientific_name   TEXT NOT NULL,
    rank              TEXT,
    kingdom           TEXT,
    phylum            TEXT,
    class             TEXT,
    "order"           TEXT,
    family            TEXT,
    genus             TEXT,
    species           TEXT,
    authority         TEXT,
    status            TEXT,
    common_names      TEXT NOT NULL DEFAULT '[]',
    source_provider   TEXT,
    source_record_id  TEXT,
    retrieved_at      TEXT,
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL
);
CREATE UNIQUE INDEX taxa_aphia ON taxa(aphia_id) WHERE aphia_id IS NOT NULL;
CREATE INDEX taxa_name ON taxa(scientific_name);

-- Append-only: a new row supersedes the previous one for the same subject.
CREATE TABLE taxonomic_identifications (
    id                  TEXT PRIMARY KEY,
    subject_type        TEXT NOT NULL,
    subject_id          TEXT NOT NULL,
    taxon_id            TEXT REFERENCES taxa(id),
    ranks               TEXT NOT NULL DEFAULT '{}',
    display_name        TEXT NOT NULL,
    display_rank        TEXT,
    common_name         TEXT,
    aphia_id            INTEGER,
    alternatives        TEXT NOT NULL DEFAULT '[]',
    source              TEXT NOT NULL,
    model_family        TEXT,
    model_version       TEXT,
    calibrated          INTEGER NOT NULL DEFAULT 0,
    verification_state  TEXT NOT NULL DEFAULT 'AI_UNVERIFIED',
    created_by_user_id  TEXT,
    supersedes_id       TEXT,
    rationale           TEXT,
    is_current          INTEGER NOT NULL DEFAULT 1,
    created_at          TEXT NOT NULL
);
CREATE INDEX identifications_subject ON taxonomic_identifications(subject_type, subject_id, is_current);

CREATE TABLE reviews (
    id                TEXT PRIMARY KEY,
    subject_type      TEXT NOT NULL,
    subject_id        TEXT NOT NULL,
    reviewer_user_id  TEXT,
    reviewer_role     TEXT,
    from_state        TEXT,
    to_state          TEXT NOT NULL,
    rationale         TEXT,
    created_at        TEXT NOT NULL
);
CREATE INDEX reviews_subject ON reviews(subject_type, subject_id);

CREATE TABLE biological_facts (
    id                TEXT PRIMARY KEY,
    taxon_id          TEXT NOT NULL REFERENCES taxa(id) ON DELETE CASCADE,
    field             TEXT NOT NULL,
    value_text        TEXT,
    value_json        TEXT,
    source_provider   TEXT NOT NULL,
    source_record_id  TEXT,
    source_url        TEXT,
    license           TEXT,
    retrieved_at      TEXT NOT NULL,
    created_at        TEXT NOT NULL
);
CREATE INDEX biological_facts_taxon ON biological_facts(taxon_id, field);
