-- Per-frame track geometry for remote overlays: a bounded, downsampled list of keyframes
-- ({t_s, bbox, polygon?, visible}) derived on the desktop. Full masks stay local.
ALTER TABLE video_tracks ADD COLUMN keyframes jsonb;
