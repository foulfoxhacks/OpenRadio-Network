# ADR-0002: JSON seed data first, PostgreSQL schema in parallel
Status: accepted (2026-12-03)

Context: no database host exists yet, and seed data must be reviewable in pull requests.
Decision: the API reads versioned JSON from `data/seed/`. The PostGIS schema (`data/schemas/migrations`) is
developed and CI-tested alongside it. A loader will move seed JSON into PostgreSQL behind the same `Store` API.
Consequences: contributions are reviewable diffs today; scale features (search, contributions, feeds) wait for the DB loader.
