-- Merging the pull feed into local records. A received record is merged once; a newer
-- version resets merged_at so it is considered again.
ALTER TABLE remote_records ADD COLUMN merged_at TEXT;
ALTER TABLE remote_records ADD COLUMN merge_outcome TEXT;
CREATE INDEX remote_records_unmerged ON remote_records(merged_at);

-- Optional organization a selected dive is shared with (its reviewers can then review it).
ALTER TABLE sync_selection ADD COLUMN org_id TEXT;
