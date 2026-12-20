-- AI condition suggestion for a coral encounter (ADR 0017), e.g.
-- {"flags": {"possible_bleaching": {"score", "flag", "threshold"}}, "provenance", ...}.
-- Always AI_UNVERIFIED: a person applies it to an observation's condition explicitly.
ALTER TABLE encounters ADD COLUMN condition_suggestion TEXT;
