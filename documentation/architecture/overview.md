# Architecture overview (implemented state)

```
            ┌──────────────── services/api (axum) ────────────────┐
 data/seed ─▶ Store::load ─ policy filter ─▶ JSON API /api/v1     │
   (JSON)   │   (openradio-policy)         ├▶ SSR pages + JSON-LD │
            │                              ├▶ sitemaps, robots,   │
            │                              │  llms.txt            │
            └──────────────────────────────┴▶ seo-audit (CI) ─────┘
 packages/radio-schema  — shared types (integer Hz, talkgroups, provenance, geography)
 packages/sdrtrunk      — SDRTrunk v4 playlists (used by /api/v1/systems/{id}/sdrtrunk.xml)
 data/schemas           — PostgreSQL + PostGIS target schema (CI-tested); `openradio-sql` loads the seed into it
 tools/oaes             — engineering automation (see documentation/operations/oaes.md)
```

Key decisions are in `documentation/decisions/`. The JSON seed store is deliberate for the pilot.
The next step is loading the same data into PostgreSQL behind the same `Store` interface (ADR-0002).
