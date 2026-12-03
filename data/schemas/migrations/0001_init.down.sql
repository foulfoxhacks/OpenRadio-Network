BEGIN;
DROP VIEW IF EXISTS public_receiver_nodes, public_talkgroups, public_radio_systems, publishable_sources;
DROP TABLE IF EXISTS audit_events, playlist_items, playlists, user_favorites, call_records, live_feeds, feed_categories, receiver_nodes,
  moderation_actions, verification_events, contributions, provenance_records, channels, talkgroups, frequencies, radio_sites,
  radio_system_counties, radio_systems, agencies, protocols, user_profiles, source_snapshots, source_licenses, source_registry,
  municipalities, counties, states, countries CASCADE;
DROP FUNCTION IF EXISTS audit_events_immutable();
DROP TYPE IF EXISTS feed_status, radio_protocol, moderation_status, redistribution, source_class, verification_status;
COMMIT;
