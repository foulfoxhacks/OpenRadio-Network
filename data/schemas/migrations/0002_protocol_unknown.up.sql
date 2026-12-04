-- Air interface not stated by the cited sources (e.g. a state page that names a
-- statewide system without saying whether it is P25).
ALTER TYPE radio_protocol ADD VALUE IF NOT EXISTS 'unknown';
INSERT INTO protocols VALUES ('unknown', 'Not yet recorded') ON CONFLICT DO NOTHING;
