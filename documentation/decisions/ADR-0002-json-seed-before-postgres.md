# ADR-0002: JSON seed data first, PostgreSQL schema in parallel
Status: accepted (2026-12-03)

Context: no database host exists yet, and seed data must be reviewable in pull requests.
Decision: the API reads versioned JSON from `data/seed/`. The PostGIS schema (`data/schemas/migrations`) is
developed and CI-tested alongside it. A loader will move seed JSON into PostgreSQL behind the same `Store` API.
Consequences: contributions are reviewable diffs today; scale features (search, contributions, feeds) wait for the DB loader.

Update (2026-12-03): the loader exists. `cargo run -p openradio-api --bin openradio-sql > load.sql`, then
`psql -v ON_ERROR_STOP=1 -f load.sql` after the migrations. It writes only what the `Store` admitted. It
upserts by natural key and replaces its own seed provenance, so re-running is safe. CI loads it twice into
PostGIS and checks for identical results. Rows removed from the seed are not deleted from the database. The
API still reads JSON; moving it onto PostgreSQL is the next step.
