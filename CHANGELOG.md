# Changelog

## Unreleased — 2026-12-03 (branch `oaes/foundation`)
### Added
- Rust workspace: `openradio-types`, `openradio-sdrtrunk`, `openradio-policy`, `openradio-api`, `oaes`.
- Source acquisition policy engine with a restricted-domain list, review freshness, field allow-lists, and a CI report.
- Ohio pilot data: 88 counties (Census FIPS, all `not_assessed`) and the MARCS-IP seed record (`unverified`).
- Free read-only API (`/api/v1`) with pagination, region/county filters, attribution metadata and an OpenAPI 3.1 document.
- SDRTrunk v4 playlist generation, validation, CSV import and diff, with golden-file tests.
- Server-rendered directory under `/countries/...`, `/systems/...`, `/tools/sdrtrunk/`, `/api/docs/`, `/about/sources/`.
- SEO/AEO/GEO layer: JSON-LD graph, Open Graph, split sitemap index with branded XSL, robots.txt, llms.txt,
  llms-full.txt, and the release-blocking `seo-audit`.
- PostgreSQL + PostGIS schema with constraint tests (CI applies up/test/down/up).
- OAES: task intake and classification, lifecycle state machine, quality-gate and protected-path planning, provider-neutral
  agent runs in git worktrees with bounded repair, status reports, handoff validation, and six GitHub workflows.
### Changed
- Policy pack files moved to the locations named in `README-POLICIES.md` (`LICENSES/`, `.github/`).
