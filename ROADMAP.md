# Roadmap

Status labels: **done** (implemented and tested), **partial**, **planned**, **blocked** (external dependency).
Updated 2026-12-04. A phase is done only when it has working code and test evidence.

| Phase | Item | Status |
|---|---|---|
| 0 Research & compliance | Competitive matrix, third-party terms register, source policy | done (`documentation/research`, `licensing/`) |
| 0 | FCC ULS bulk file verification | blocked: fcc.gov refused automated fetch; verify manually |
| 1 Foundation | Domain types, policy engine, read-only API, provenance on every record | done |
| 1 | PostgreSQL + PostGIS schema with constraint tests | done (CI) |
| 1 | DB loader (seed JSON → PostgreSQL) | done (CI-verified load, idempotent) |
| 1 | API on PostgreSQL | planned |
| 1 | Authentication, RBAC, admin interface | planned |
| 2 Ohio directory | 88-county inventory, region and county pages | partial: 2 assessed, 3 in progress, each with cited official sources |
| 2 | Coverage explorer, shareable county comparisons, and public coverage API | done |
| 2 | Search by exact frequency or hexadecimal talkgroup ID | done |
| 2 | FCC licence pages (one per callsign, merged across counties) and related State of Ohio trunked licences on the MARCS page | done |
| 2 | MARCS-IP sites/talkgroups, independent systems | planned: needs permitted sources |
| 3 Studio | SDRTrunk v4 render / validate / CSV import / diff, API download | done |
| 3 | Server-rendered site and talkgroup selection, preview, and validated XML download | done |
| 3 | Browser-local XML checking and P25 talkgroup alias comparison | done |
| 3 | Saved profiles and compatibility tests against SDRTrunk binaries | planned |
| 3 | Trunk Recorder exports (talkgroupsFile CSV, P25 `systems` entry, conventional channelFile CSV per county) and SDRTrunk conventional analog FM playlists per county from FCC base/repeater licences | done (formats checked against Trunk Recorder docs/CONFIGURE.md and SDRTrunk source) |
| 3 | DSDPlus and Unitrunker exports | blocked: DSDPlus formats are documented only inside its download; Unitrunker publishes no import format |
| 3 | Statewide and county playlist generation with automatic validation; configurable listening and autostart settings | planned (idea) |
| 3 | Public programming API (frequencies, talkgroups, exports) | planned (idea; builds on the read-only API) |
| 5 | Community-maintained frequency and talkgroup databases | planned (idea; needs contributions and moderation) |
| UX | ZIP (Census ZCTA), city/town (Census places) and state search; geographic state map, county maps per state, county locator maps (`tools/census/geo.py`, Census public-domain files) | done |
| UX | Front page: research progress (assessed and in progress), statewide-network grid, state grid with per-state progress | done |
| 4 Live | Reviewed provider feeds (`data/seed/feeds`, load-time validation), `/listen/` directory, per-feed player, Live audio sections on state, county and system pages, `/api/v1/feeds`, provider application form, browser-local favorites | done; no feed has passed review yet |
| 4 Live | Node agent, audio gateway, call archives, alerts, listener counts | planned (schema constraints exist) |
| 5 Community | Contributions, moderation, verification, reputation | planned (schema exists) |
| 6 National | Every US state, DC and territory (3,234 county equivalents) with FCC licence pages nationwide (105,771 licence entries, weekly) | done; statewide systems recorded from official state pages for 27 states (MI, IN, MN, CO, IA, WV, MS, KS, AR, MO, DE, PA, LA, WY, UT, WI, IL, CT, TN, NJ, NE, MD, SC, NC, ND, AK, KY); 1,604 counties in progress. ND, AK and KY record the system only (under construction, or coverage by area not stated). Maine's official pages were not reachable; most other states have no single shared statewide network and need county-level research |
| 6 National | Other countries | planned: data-only change |
| SEO/AEO/GEO | SSR pages, JSON-LD, split sitemaps + XSL, robots, llms.txt, release-blocking audit | done |
| SEO | IndexNow live (submitted on every deploy); Search Console / Bing verification, webhooks, Discoverability dashboard | Search Console / Bing need site verification by the maintainer |
| OAES 1 | AGENTS.md, role instructions, schemas, handoff template | done |
| OAES 2 | Issue intake, classification, specification, labels | done (workflow untested on GitHub until merged) |
| OAES 2 | Agent execution with worktrees, bounded repair, PR creation | done locally; blocked on GitHub: `ANTHROPIC_API_KEY` |
| OAES 3 | Independent review, gates, protected-path approval, security scans | done; AI review blocked on the secret |
| OAES 4 | Daily status report, stale tasks, doc drift, workflow health | done |
| OAES 5 | Engineering Control Center dashboard | planned (status report and labels are its data source) |
| OAES 6 | Self-improvement proposals from failure metrics | planned |
