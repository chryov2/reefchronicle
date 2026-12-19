-- Phase 8–9: conservation hierarchy, persistent reef entities, matching, contributions.
-- Organization → Project → Dive Site → Monitoring Plot → Survey → Observation → Entity.

CREATE TABLE organizations (
    id            TEXT PRIMARY KEY,
    slug          TEXT,
    name          TEXT NOT NULL,
    kind          TEXT NOT NULL DEFAULT 'CONSERVATION_ORG',
    description   TEXT,
    website_url   TEXT,
    donation_url  TEXT,
    country_code  TEXT,
    visibility    TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at    TEXT NOT NULL,
    updated_at    TEXT NOT NULL,
    version       INTEGER NOT NULL DEFAULT 1,
    deleted_at    TEXT
);

CREATE TABLE conservation_projects (
    id                    TEXT PRIMARY KEY,
    org_id                TEXT REFERENCES organizations(id) ON DELETE SET NULL,
    slug                  TEXT,
    name                  TEXT NOT NULL,
    description           TEXT,
    status                TEXT NOT NULL DEFAULT 'ACTIVE',
    started_on            TEXT,
    ended_on              TEXT,
    visibility            TEXT NOT NULL DEFAULT 'PRIVATE',
    location_visibility   TEXT NOT NULL DEFAULT 'PRIVATE',
    accepts_contributions INTEGER NOT NULL DEFAULT 1,
    entity_code_prefix    TEXT NOT NULL DEFAULT 'COR',
    next_entity_number    INTEGER NOT NULL DEFAULT 1,
    next_plot_number      INTEGER NOT NULL DEFAULT 1,
    created_at            TEXT NOT NULL,
    updated_at            TEXT NOT NULL,
    version               INTEGER NOT NULL DEFAULT 1,
    deleted_at            TEXT
);

CREATE TABLE dive_sites (
    id                   TEXT PRIMARY KEY,
    org_id               TEXT,
    name                 TEXT NOT NULL,
    country_code         TEXT,
    region               TEXT,
    latitude             REAL,
    longitude            REAL,
    location_precision_m REAL,
    description          TEXT,
    depth_min_m          REAL,
    depth_max_m          REAL,
    sensitive            INTEGER NOT NULL DEFAULT 0,
    visibility           TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL,
    version              INTEGER NOT NULL DEFAULT 1,
    deleted_at           TEXT
);

CREATE TABLE monitoring_plots (
    id           TEXT PRIMARY KEY,
    project_id   TEXT NOT NULL REFERENCES conservation_projects(id) ON DELETE CASCADE,
    site_id      TEXT REFERENCES dive_sites(id) ON DELETE SET NULL,
    code         TEXT NOT NULL,
    name         TEXT,
    description  TEXT,
    depth_min_m  REAL,
    depth_max_m  REAL,
    latitude     REAL,
    longitude    REAL,
    radius_m     REAL,
    landmarks    TEXT NOT NULL DEFAULT '[]',
    visibility   TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at   TEXT NOT NULL,
    updated_at   TEXT NOT NULL,
    version      INTEGER NOT NULL DEFAULT 1,
    deleted_at   TEXT
);
CREATE INDEX monitoring_plots_project ON monitoring_plots(project_id);
CREATE INDEX monitoring_plots_site ON monitoring_plots(site_id);

CREATE TABLE surveys (
    id                TEXT PRIMARY KEY,
    project_id        TEXT NOT NULL REFERENCES conservation_projects(id) ON DELETE CASCADE,
    plot_id           TEXT REFERENCES monitoring_plots(id) ON DELETE SET NULL,
    dive_id           TEXT REFERENCES dives(id) ON DELETE SET NULL,
    surveyed_at       TEXT,
    surveyor_user_id  TEXT,
    method            TEXT NOT NULL DEFAULT 'VIDEO_TRANSECT',
    notes             TEXT,
    status            TEXT NOT NULL DEFAULT 'DRAFT',
    visibility        TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at        TEXT NOT NULL,
    updated_at        TEXT NOT NULL,
    version           INTEGER NOT NULL DEFAULT 1,
    deleted_at        TEXT
);
CREATE INDEX surveys_plot ON surveys(plot_id);
CREATE INDEX surveys_dive ON surveys(dive_id);

CREATE TABLE persistent_reef_entities (
    id                        TEXT PRIMARY KEY,
    project_id                TEXT NOT NULL REFERENCES conservation_projects(id) ON DELETE CASCADE,
    plot_id                   TEXT REFERENCES monitoring_plots(id) ON DELETE SET NULL,
    code                      TEXT NOT NULL,
    kind                      TEXT NOT NULL DEFAULT 'CORAL_COLONY',
    name                      TEXT,
    description               TEXT,
    taxon_id                  TEXT,
    taxon_name                TEXT,
    taxon_ranks               TEXT,
    depth_m                   REAL,
    landmarks                 TEXT NOT NULL DEFAULT '[]',
    first_observed_at         TEXT,
    last_observed_at          TEXT,
    reference_media_asset_id  TEXT,
    reference_observation_id  TEXT,
    status                    TEXT NOT NULL DEFAULT 'ACTIVE',
    merged_into_entity_id     TEXT,
    created_by_user_id        TEXT,
    visibility                TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at                TEXT NOT NULL,
    updated_at                TEXT NOT NULL,
    version                   INTEGER NOT NULL DEFAULT 1,
    deleted_at                TEXT,
    UNIQUE (project_id, code)
);
CREATE INDEX entities_plot ON persistent_reef_entities(plot_id);

CREATE TABLE observations (
    id                  TEXT PRIMARY KEY,
    survey_id           TEXT REFERENCES surveys(id) ON DELETE SET NULL,
    project_id          TEXT REFERENCES conservation_projects(id) ON DELETE SET NULL,
    plot_id             TEXT REFERENCES monitoring_plots(id) ON DELETE SET NULL,
    dive_id             TEXT REFERENCES dives(id) ON DELETE SET NULL,
    media_asset_id      TEXT REFERENCES media_assets(id) ON DELETE SET NULL,
    encounter_id        TEXT REFERENCES encounters(id) ON DELETE SET NULL,
    video_track_id      TEXT REFERENCES video_tracks(id) ON DELETE SET NULL,
    entity_id           TEXT REFERENCES persistent_reef_entities(id) ON DELETE SET NULL,
    observed_at         TEXT,
    time_s              REAL,
    depth_m             REAL,
    depth_source        TEXT,
    taxon_name          TEXT,
    taxon_ranks         TEXT,
    condition           TEXT NOT NULL DEFAULT '{}',
    coverage_note       TEXT,
    notes               TEXT,
    landmarks           TEXT NOT NULL DEFAULT '[]',
    thumbnail_path      TEXT,
    embedding_path      TEXT,
    shape_descriptor    TEXT,
    match_status        TEXT NOT NULL DEFAULT 'UNMATCHED',
    verification_state  TEXT NOT NULL DEFAULT 'AI_UNVERIFIED',
    visibility          TEXT NOT NULL DEFAULT 'PRIVATE',
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL,
    version             INTEGER NOT NULL DEFAULT 1,
    deleted_at          TEXT
);
CREATE INDEX observations_entity ON observations(entity_id);
CREATE INDEX observations_encounter ON observations(encounter_id);
CREATE INDEX observations_plot ON observations(plot_id);

-- Ranked candidates per observation and method. Decisions supersede, never overwrite.
CREATE TABLE match_proposals (
    id                   TEXT PRIMARY KEY,
    observation_id       TEXT NOT NULL REFERENCES observations(id) ON DELETE CASCADE,
    candidate_entity_id  TEXT NOT NULL REFERENCES persistent_reef_entities(id) ON DELETE CASCADE,
    rank                 INTEGER NOT NULL,
    overall_score        INTEGER NOT NULL,
    components           TEXT NOT NULL DEFAULT '{}',
    method               TEXT NOT NULL,
    status               TEXT NOT NULL DEFAULT 'UNVERIFIED',
    decided_by_user_id   TEXT,
    decided_at           TEXT,
    decision_note        TEXT,
    provenance           TEXT,
    mock                 INTEGER NOT NULL DEFAULT 0,
    job_id               TEXT,
    created_at           TEXT NOT NULL,
    updated_at           TEXT NOT NULL
);
CREATE INDEX match_proposals_obs ON match_proposals(observation_id, method, rank);

CREATE TABLE contributions (
    id               TEXT PRIMARY KEY,
    dive_id          TEXT NOT NULL REFERENCES dives(id) ON DELETE CASCADE,
    project_id       TEXT NOT NULL REFERENCES conservation_projects(id) ON DELETE CASCADE,
    plot_id          TEXT REFERENCES monitoring_plots(id) ON DELETE SET NULL,
    site_id          TEXT,
    user_id          TEXT,
    status           TEXT NOT NULL DEFAULT 'OFFERED',
    reason           TEXT,
    distance_m       REAL,
    consented_at     TEXT,
    declined_at      TEXT,
    observation_ids  TEXT NOT NULL DEFAULT '[]',
    review_note      TEXT,
    usage_note       TEXT,
    created_at       TEXT NOT NULL,
    updated_at       TEXT NOT NULL,
    version          INTEGER NOT NULL DEFAULT 1,
    deleted_at       TEXT,
    UNIQUE (dive_id, project_id)
);
