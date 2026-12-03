-- OpenRadio core schema (PostgreSQL 15+ with PostGIS 3).
-- Design rules:
--   * Every public reference row links to provenance_records; conflicting observations are kept, never merged away.
--   * Geography is hierarchical and international: countries -> admin_areas (any depth) -> municipalities.
--   * Source policy lives in source_registry; ingestion refuses sources whose policy check fails (enforced in code
--     by openradio-policy and here by the `admitted` flag + publishable view).
BEGIN;
CREATE EXTENSION IF NOT EXISTS postgis;
CREATE EXTENSION IF NOT EXISTS pgcrypto;

CREATE TYPE verification_status AS ENUM ('unverified', 'community_confirmed', 'official_source', 'disputed', 'retired');
CREATE TYPE source_class        AS ENUM ('public_record', 'licensed', 'community', 'user_import');
CREATE TYPE redistribution      AS ENUM ('none', 'internal_only', 'attribution_required', 'public');
CREATE TYPE moderation_status   AS ENUM ('pending', 'approved', 'rejected', 'quarantined', 'withdrawn');
CREATE TYPE radio_protocol      AS ENUM ('p25_phase1', 'p25_phase2', 'p25', 'dmr', 'nxdn', 'analog_fm', 'other');
CREATE TYPE feed_status         AS ENUM ('draft', 'pending_review', 'authorized', 'live', 'paused', 'revoked');

-- Geography ------------------------------------------------------------------------------------------
CREATE TABLE countries (
  code        char(2) PRIMARY KEY CHECK (code ~ '^[A-Z]{2}$'),
  name        text NOT NULL,
  slug        text NOT NULL UNIQUE,
  boundary    geometry(MultiPolygon, 4326)
);
CREATE TABLE states (  -- first-level divisions of any country (state, province, region); name kept per blueprint
  code        text PRIMARY KEY CHECK (code ~ '^[A-Z]{2}-[A-Z0-9]{1,3}$'),  -- ISO 3166-2
  country     char(2) NOT NULL REFERENCES countries,
  name        text NOT NULL,
  slug        text NOT NULL,
  kind        text NOT NULL DEFAULT 'state',
  fips        text,
  boundary    geometry(MultiPolygon, 4326),
  UNIQUE (country, slug)
);
CREATE TABLE counties (
  id          bigserial PRIMARY KEY,
  state       text NOT NULL REFERENCES states,
  fips        text UNIQUE,
  name        text NOT NULL,
  slug        text NOT NULL,
  kind        text NOT NULL DEFAULT 'county',
  boundary    geometry(MultiPolygon, 4326),
  assessment  jsonb NOT NULL DEFAULT '{"status":"not_assessed"}',
  UNIQUE (state, slug)
);
CREATE TABLE municipalities (
  id          bigserial PRIMARY KEY,
  county      bigint NOT NULL REFERENCES counties,
  name        text NOT NULL,
  slug        text NOT NULL,
  location    geometry(Point, 4326),
  UNIQUE (county, slug)
);

-- Sources and provenance -------------------------------------------------------------------------------
CREATE TABLE source_registry (
  id                   text PRIMARY KEY,
  name                 text NOT NULL,
  class                source_class NOT NULL,
  acquisition          text NOT NULL CHECK (acquisition <> 'scrape'),
  authorization_status jsonb NOT NULL,
  homepage             text,
  permitted_fields     text[] NOT NULL CHECK (cardinality(permitted_fields) > 0),
  storage_permitted    boolean NOT NULL,
  redistribution       redistribution NOT NULL,
  retention_days       integer CHECK (retention_days >= 0),
  attribution          text,
  rate_limit_per_minute integer CHECK (rate_limit_per_minute > 0),
  last_policy_review   date NOT NULL,
  revoked              boolean NOT NULL DEFAULT false,
  admitted             boolean NOT NULL DEFAULT false,  -- set only by the policy engine
  CHECK (storage_permitted OR redistribution = 'none'),
  CHECK (redistribution <> 'attribution_required' OR coalesce(attribution, '') <> ''),
  CHECK (class <> 'user_import' OR redistribution IN ('none', 'internal_only'))
);
CREATE TABLE source_licenses (
  id          bigserial PRIMARY KEY,
  source_id   text NOT NULL REFERENCES source_registry,
  license     text NOT NULL,
  evidence    text NOT NULL,
  scope       text NOT NULL,
  valid_from  date NOT NULL,
  valid_until date,
  CHECK (valid_until IS NULL OR valid_until >= valid_from)
);
CREATE TABLE source_snapshots (
  id          bigserial PRIMARY KEY,
  source_id   text NOT NULL REFERENCES source_registry,
  retrieved_at timestamptz NOT NULL DEFAULT now(),
  sha256      text NOT NULL CHECK (sha256 ~ '^[0-9a-f]{64}$'),
  object_key  text,
  row_count   integer,
  expires_at  timestamptz
);

-- Identity -------------------------------------------------------------------------------------------
CREATE TABLE user_profiles (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  handle       text NOT NULL UNIQUE CHECK (handle ~ '^[a-z0-9_-]{3,32}$'),
  display_name text,
  roles        text[] NOT NULL DEFAULT '{contributor}',
  reputation   integer NOT NULL DEFAULT 0,
  created_at   timestamptz NOT NULL DEFAULT now()
);

-- Reference data ---------------------------------------------------------------------------------------
CREATE TABLE protocols (code radio_protocol PRIMARY KEY, label text NOT NULL);
INSERT INTO protocols VALUES ('p25_phase1','APCO P25 Phase I'),('p25_phase2','APCO P25 Phase II'),('p25','APCO P25'),('dmr','DMR'),('nxdn','NXDN'),('analog_fm','Analog FM'),('other','Other');

CREATE TABLE agencies (
  id          bigserial PRIMARY KEY,
  slug        text NOT NULL UNIQUE,
  name        text NOT NULL,
  state       text REFERENCES states,
  county      bigint REFERENCES counties,
  kind        text,
  verification verification_status NOT NULL DEFAULT 'unverified'
);
CREATE TABLE radio_systems (
  id          text PRIMARY KEY,
  slug        text NOT NULL UNIQUE,
  name        text NOT NULL,
  state       text NOT NULL REFERENCES states,
  scope       text NOT NULL,
  protocol    radio_protocol NOT NULL REFERENCES protocols,
  operator    text,
  description text,
  wacn        text, system_id text,
  verification verification_status NOT NULL DEFAULT 'unverified',
  updated_at  timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE radio_system_counties (system_id text REFERENCES radio_systems ON DELETE CASCADE, county bigint REFERENCES counties, PRIMARY KEY (system_id, county));
CREATE TABLE radio_sites (
  id          text PRIMARY KEY,
  system_id   text NOT NULL REFERENCES radio_systems ON DELETE CASCADE,
  name        text NOT NULL,
  county      bigint REFERENCES counties,
  -- Published at the precision the source allows; never more precise.
  location    geometry(Point, 4326),
  location_precision_m integer CHECK (location_precision_m >= 0),
  verification verification_status NOT NULL DEFAULT 'unverified'
);
CREATE TABLE frequencies (
  id          bigserial PRIMARY KEY,
  site_id     text REFERENCES radio_sites ON DELETE CASCADE,
  hz          bigint NOT NULL CHECK (hz BETWEEN 25000000 AND 1300000000),
  role        text NOT NULL CHECK (role IN ('control', 'alternate_control', 'voice', 'conventional')),
  description text,
  verification verification_status NOT NULL DEFAULT 'unverified',
  UNIQUE (site_id, hz, role)
);
CREATE TABLE talkgroups (
  system_id   text NOT NULL REFERENCES radio_systems ON DELETE CASCADE,
  decimal_id  integer NOT NULL CHECK (decimal_id BETWEEN 1 AND 65535),
  alpha_tag   text NOT NULL,
  description text,
  category    text,
  agency_id   bigint REFERENCES agencies,
  county      bigint REFERENCES counties,
  encrypted   boolean NOT NULL DEFAULT false,
  verification verification_status NOT NULL DEFAULT 'unverified',
  PRIMARY KEY (system_id, decimal_id)
);
CREATE TABLE channels (  -- conventional channels
  id          bigserial PRIMARY KEY,
  state       text NOT NULL REFERENCES states,
  agency_id   bigint REFERENCES agencies,
  hz          bigint NOT NULL CHECK (hz BETWEEN 25000000 AND 1300000000),
  mode        text NOT NULL,
  tone        text,
  alpha_tag   text NOT NULL,
  verification verification_status NOT NULL DEFAULT 'unverified'
);

CREATE TABLE provenance_records (
  id           bigserial PRIMARY KEY,
  entity_type  text NOT NULL CHECK (entity_type IN ('radio_system','radio_site','frequency','talkgroup','channel','agency','county','live_feed')),
  entity_key   text NOT NULL,
  source_id    text NOT NULL REFERENCES source_registry,
  source_ref   text,
  acquisition  text NOT NULL,
  contributor  uuid REFERENCES user_profiles,
  observed_at  date NOT NULL,
  verified_at  date,
  license      text,
  confidence   smallint NOT NULL DEFAULT 0 CHECK (confidence BETWEEN 0 AND 100),
  observation  jsonb NOT NULL DEFAULT '{}',  -- the raw claimed values, kept even when they conflict
  notes        text
);
CREATE INDEX provenance_entity ON provenance_records (entity_type, entity_key);

-- Community ------------------------------------------------------------------------------------------
CREATE TABLE contributions (
  id           bigserial PRIMARY KEY,
  contributor  uuid NOT NULL REFERENCES user_profiles,
  submitted_at timestamptz NOT NULL DEFAULT now(),
  entity_type  text NOT NULL,
  entity_key   text,
  payload      jsonb NOT NULL,
  source_ref   text NOT NULL CHECK (source_ref <> ''),
  state        text REFERENCES states,
  rights_confirmed boolean NOT NULL CHECK (rights_confirmed),
  verification verification_status NOT NULL DEFAULT 'unverified',
  moderation   moderation_status NOT NULL DEFAULT 'pending',
  revision_of  bigint REFERENCES contributions
);
CREATE TABLE verification_events (
  id           bigserial PRIMARY KEY,
  contribution_id bigint REFERENCES contributions,
  entity_type  text NOT NULL,
  entity_key   text NOT NULL,
  verifier     uuid NOT NULL REFERENCES user_profiles,
  result       verification_status NOT NULL,
  evidence     text NOT NULL,
  at           timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE moderation_actions (
  id           bigserial PRIMARY KEY,
  moderator    uuid NOT NULL REFERENCES user_profiles,
  target_type  text NOT NULL,
  target_key   text NOT NULL,
  action       text NOT NULL CHECK (action IN ('approve','reject','quarantine','takedown','restore','lock')),
  reason       text NOT NULL,
  at           timestamptz NOT NULL DEFAULT now()
);

-- Live, receivers, calls -------------------------------------------------------------------------------
CREATE TABLE receiver_nodes (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  owner        uuid NOT NULL REFERENCES user_profiles,
  name         text NOT NULL,
  location     geometry(Point, 4326),               -- private; never exposed directly
  public_precision_m integer NOT NULL DEFAULT 10000 CHECK (public_precision_m >= 1000),
  paused       boolean NOT NULL DEFAULT false,
  revoked_at   timestamptz,
  last_seen_at timestamptz
);
CREATE TABLE feed_categories (id smallserial PRIMARY KEY, slug text NOT NULL UNIQUE, name text NOT NULL);
CREATE TABLE live_feeds (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  slug         text NOT NULL UNIQUE,
  node_id      uuid NOT NULL REFERENCES receiver_nodes,
  category_id  smallint REFERENCES feed_categories,
  title        text NOT NULL,
  description  text,
  state        text REFERENCES states,
  status       feed_status NOT NULL DEFAULT 'draft',
  authorization_basis text,
  eligibility_reviewed_by uuid REFERENCES user_profiles,
  eligibility_reviewed_at timestamptz,
  recording_permitted boolean NOT NULL DEFAULT false,
  -- A feed cannot be authorized or live without a recorded basis and eligibility review.
  CHECK (status NOT IN ('authorized','live') OR (authorization_basis IS NOT NULL AND eligibility_reviewed_at IS NOT NULL))
);
CREATE TABLE call_records (
  id           bigserial PRIMARY KEY,
  feed_id      uuid NOT NULL REFERENCES live_feeds,
  system_id    text REFERENCES radio_systems,
  talkgroup    integer,
  started_at   timestamptz NOT NULL,
  duration_ms  integer NOT NULL CHECK (duration_ms > 0),
  object_key   text,
  codec        text,
  expires_at   timestamptz NOT NULL,
  taken_down_at timestamptz
);
CREATE INDEX call_records_lookup ON call_records (system_id, talkgroup, started_at DESC);

-- User tools -----------------------------------------------------------------------------------------
CREATE TABLE user_favorites (user_id uuid REFERENCES user_profiles ON DELETE CASCADE, target_type text NOT NULL, target_key text NOT NULL, created_at timestamptz NOT NULL DEFAULT now(), PRIMARY KEY (user_id, target_type, target_key));
CREATE TABLE playlists (
  id           uuid PRIMARY KEY DEFAULT gen_random_uuid(),
  owner        uuid NOT NULL REFERENCES user_profiles ON DELETE CASCADE,
  name         text NOT NULL,
  format       text NOT NULL DEFAULT 'sdrtrunk-v4',
  private      boolean NOT NULL DEFAULT true,
  created_at   timestamptz NOT NULL DEFAULT now()
);
CREATE TABLE playlist_items (
  playlist_id  uuid REFERENCES playlists ON DELETE CASCADE,
  system_id    text NOT NULL REFERENCES radio_systems,
  decimal_id   integer,
  site_id      text REFERENCES radio_sites,
  priority     smallint CHECK (priority = -1 OR priority BETWEEN 1 AND 100),
  alias        text,
  UNIQUE NULLS NOT DISTINCT (playlist_id, system_id, decimal_id, site_id)
);

-- Audit ----------------------------------------------------------------------------------------------
CREATE TABLE audit_events (
  id           bigserial PRIMARY KEY,
  at           timestamptz NOT NULL DEFAULT now(),
  actor        uuid REFERENCES user_profiles,
  actor_kind   text NOT NULL CHECK (actor_kind IN ('user','agent','system')),
  action       text NOT NULL,
  target_type  text,
  target_key   text,
  detail       jsonb NOT NULL DEFAULT '{}'
);
-- Append-only: no updates or deletes on the audit log.
CREATE FUNCTION audit_events_immutable() RETURNS trigger LANGUAGE plpgsql AS $$ BEGIN RAISE EXCEPTION 'audit_events is append-only'; END $$;
CREATE TRIGGER audit_events_no_change BEFORE UPDATE OR DELETE ON audit_events FOR EACH ROW EXECUTE FUNCTION audit_events_immutable();

-- Public exposure: only entities with at least one observation from an admitted, publishable source.
CREATE VIEW publishable_sources AS
  SELECT id FROM source_registry WHERE admitted AND NOT revoked AND storage_permitted AND redistribution IN ('attribution_required', 'public');
CREATE VIEW public_radio_systems AS
  SELECT s.* FROM radio_systems s
  WHERE EXISTS (SELECT 1 FROM provenance_records p JOIN publishable_sources ps ON ps.id = p.source_id
                WHERE p.entity_type = 'radio_system' AND p.entity_key = s.id);
CREATE VIEW public_talkgroups AS
  SELECT t.* FROM talkgroups t
  WHERE EXISTS (SELECT 1 FROM provenance_records p JOIN publishable_sources ps ON ps.id = p.source_id
                WHERE p.entity_type = 'talkgroup' AND p.entity_key = t.system_id || ':' || t.decimal_id);
-- Public receiver view coarsens location to the provider-chosen precision.
CREATE VIEW public_receiver_nodes AS
  SELECT id, name, CASE WHEN location IS NULL THEN NULL
         ELSE ST_SnapToGrid(location, public_precision_m / 111320.0) END AS approximate_location
  FROM receiver_nodes WHERE NOT paused AND revoked_at IS NULL;
COMMIT;
