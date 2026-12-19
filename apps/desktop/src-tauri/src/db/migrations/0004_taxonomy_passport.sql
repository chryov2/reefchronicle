-- Phase 6–7: taxonomy lookup cache and the Marine Life Passport bucket list.

-- Name → record cache so repeated identifications never hit the network twice. Negative
-- results are cached too (aphia_id NULL) with a shorter life.
CREATE TABLE taxon_lookups (
    query        TEXT PRIMARY KEY,
    taxon_id     TEXT REFERENCES taxa(id) ON DELETE CASCADE,
    provider     TEXT NOT NULL,
    status       TEXT NOT NULL,              -- FOUND | NOT_FOUND | ERROR
    message      TEXT,
    looked_up_at TEXT NOT NULL
);

ALTER TABLE taxa ADD COLUMN valid_aphia_id INTEGER;
ALTER TABLE taxa ADD COLUMN valid_name TEXT;
ALTER TABLE taxa ADD COLUMN citation TEXT;
ALTER TABLE taxa ADD COLUMN source_url TEXT;
ALTER TABLE taxa ADD COLUMN facts_retrieved_at TEXT;

CREATE TABLE bucket_list_items (
    id                      TEXT PRIMARY KEY,
    owner_user_id           TEXT,
    taxon_id                TEXT REFERENCES taxa(id) ON DELETE SET NULL,
    label                   TEXT NOT NULL,
    added_at                TEXT NOT NULL,
    achieved_encounter_id   TEXT REFERENCES encounters(id) ON DELETE SET NULL,
    achieved_at             TEXT,
    created_at              TEXT NOT NULL,
    updated_at              TEXT NOT NULL,
    version                 INTEGER NOT NULL DEFAULT 1,
    deleted_at              TEXT
);
