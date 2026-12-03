-- Constraint tests run by CI after 0001_init.up.sql. Each DO block must raise; reaching the end means a check failed.
\set ON_ERROR_STOP on
INSERT INTO countries VALUES ('US', 'United States', 'united-states', NULL);
INSERT INTO states (code, country, name, slug, fips) VALUES ('US-OH', 'US', 'Ohio', 'ohio', '39');
INSERT INTO counties (state, fips, name, slug) VALUES ('US-OH', '39113', 'Montgomery', 'montgomery-county');
INSERT INTO source_registry (id, name, class, acquisition, authorization_status, permitted_fields, storage_permitted, redistribution, attribution, last_policy_review, admitted)
  VALUES ('census-tiger', 'Census', 'public_record', 'bulk_download', '{"status":"not_required"}', '{*}', true, 'public', 'US Census Bureau', '2026-12-03', true),
         ('user-import', 'Imports', 'user_import', 'file_upload', '{"status":"granted"}', '{*}', true, 'internal_only', NULL, '2026-12-03', true);
INSERT INTO radio_systems (id, slug, name, state, scope, protocol) VALUES ('s1', 's1', 'Fixture', 'US-OH', 'county', 'p25'), ('s2', 's2', 'Private', 'US-OH', 'county', 'p25');
INSERT INTO provenance_records (entity_type, entity_key, source_id, acquisition, observed_at) VALUES ('radio_system', 's1', 'census-tiger', 'bulk_download', '2026-12-03'),
  ('radio_system', 's2', 'user-import', 'file_upload', '2026-12-03');
DO $$ BEGIN ASSERT (SELECT count(*) FROM public_radio_systems) = 1, 'only s1 is publishable'; END $$;
DO $$ BEGIN INSERT INTO source_registry (id, name, class, acquisition, authorization_status, permitted_fields, storage_permitted, redistribution, last_policy_review)
  VALUES ('bad', 'x', 'public_record', 'scrape', '{}', '{a}', true, 'none', '2026-12-03'); RAISE EXCEPTION 'scrape accepted';
  EXCEPTION WHEN check_violation THEN NULL; END $$;
DO $$ BEGIN INSERT INTO source_registry (id, name, class, acquisition, authorization_status, permitted_fields, storage_permitted, redistribution, last_policy_review)
  VALUES ('bad2', 'x', 'user_import', 'file_upload', '{}', '{a}', true, 'public', '2026-12-03'); RAISE EXCEPTION 'public user import accepted';
  EXCEPTION WHEN check_violation THEN NULL; END $$;
DO $$ BEGIN INSERT INTO frequencies (hz, role) VALUES (5, 'control'); RAISE EXCEPTION 'bad frequency accepted';
  EXCEPTION WHEN check_violation THEN NULL; END $$;
DO $$ BEGIN INSERT INTO talkgroups (system_id, decimal_id, alpha_tag) VALUES ('s1', 70000, 'x'); RAISE EXCEPTION 'bad talkgroup accepted';
  EXCEPTION WHEN check_violation THEN NULL; END $$;
INSERT INTO user_profiles (handle) VALUES ('fixture');
INSERT INTO receiver_nodes (owner, name) SELECT id, 'n' FROM user_profiles;
DO $$ BEGIN INSERT INTO live_feeds (slug, node_id, title, status) SELECT 'f', id, 't', 'live' FROM receiver_nodes; RAISE EXCEPTION 'unreviewed live feed accepted';
  EXCEPTION WHEN check_violation THEN NULL; END $$;
INSERT INTO audit_events (actor_kind, action) VALUES ('system', 'test');
DO $$ BEGIN DELETE FROM audit_events; RAISE EXCEPTION 'audit delete allowed';
  EXCEPTION WHEN raise_exception THEN IF SQLERRM NOT LIKE '%append-only%' THEN RAISE; END IF; END $$;
SELECT 'migration constraint tests passed' AS result;
