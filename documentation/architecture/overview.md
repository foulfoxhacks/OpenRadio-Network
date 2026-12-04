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

## County coverage explorer

The server-rendered coverage explorer at `/coverage/` and `GET /api/v1/coverage` use the same
county query. Both accept a region code, a county name or FIPS prefix, and an assessment status
(`assessed`, `in_progress`, `not_assessed`, or `all`). The API returns the county's assessment,
its directory URL, the number of publicly documented systems tied to the county, and the
inventory source with attribution in the standard list envelope. Counts describe directory
records, and the assessment fields show what has been checked.

The comparison page takes two county keys in the form `REGION/county-slug`. Including the region
keeps common county names unambiguous. Filtered and paginated explorer views canonicalize to
the main coverage page and use `noindex,follow`. Comparisons use `noindex,follow` and stay out of
the sitemap. Coverage HTML and comparisons work without client-side JavaScript.

## SDRTrunk Studio

The Studio catalog at `/tools/sdrtrunk/` lists playlist readiness for each published system.
P25 systems with documented control channels offer a configuration form at
`/tools/sdrtrunk/{slug}/`. Its server-rendered POST previews the selected sites, alias count,
and modulation. Download posts the same selection and validates it against the same store
and playlist library used by the existing public XML API. Studio checks the rendered XML
with the library validator before returning it.

Configuration pages are excluded from indexing. The server processes the request without
saving a profile. The form accepts only selections from the published directory.
