# Competitive research and feature matrix

Researched 2026-12-03 from public pages and terms only. No competitor data, text or audio was
copied. Items marked † are general product knowledge that should be re-checked by hand before
being quoted publicly.

## Terms that constrain OpenRadio (read 2026-12-03)
| Source | Finding | Effect on OpenRadio |
|---|---|---|
| RadioReference terms (updated 2024-04-06), §8 | Use of database tables, table data or schema beyond private, non-commercial viewing needs a prior written license. §9 bars ML/AI use without a license. §6: submitters keep ownership of their public database content, and RadioReference receives a broad license. | RR data cannot seed OpenRadio. A contributor's *own* observations may be contributed directly to OpenRadio, as they own them. Registry entry `radioreference-api` is `pending` and rejected. |
| RadioReference Web Service wiki (edited 2026-09-17) | SOAP Web Service 3.1 is the production developer API. Many end-user apps need a premium subscription to download. | Optional adapter only after a written license; even then `internal_only` unless the license allows redistribution. |
| Broadcastify terms (updated 2026-07-22), §9 | Premium gives only personal listening through Broadcastify's own apps. Programmatic access, scraping, AI/ML use and any relay or re-streaming need an advance commercial license. Calls API and feed catalog are licensed via the developer program (bcfy.io). | No Broadcastify integration. OpenRadio runs its own receiver network. Registry entry `broadcastify` is `denied`. |
| FCC ULS bulk data | Public license records. Automated fetch of fcc.gov returned HTTP 403 on 2026-12-03, so file names and layouts are still unverified. | Planned connector (`fcc-uls`). Verify files and layouts by hand first. Personal contact fields excluded. |

## Feature matrix
| Capability | RadioReference † | Broadcastify † | SDRTrunk | OpenRadio today | OpenRadio planned |
|---|---|---|---|---|---|
| Geographic directory (country → state → county) | Yes | Feed listings by area | — | Yes (88 Ohio counties, international model) | All US states, then other countries |
| System / site / talkgroup reference | Yes | — | — | Schema, API and pages. Data seeding only from permitted sources. | FCC ULS connector, community contributions |
| Provenance and verification shown per record | Limited | — | — | Yes: every record has sources plus a verification badge | Verification workflow, reputation |
| Free API without subscription | Licensed SOAP API | Licensed developer program | — | Yes: read-only, no key, attribution in every response | Keys for higher-volume quotas only |
| Bulk export | Restricted | Restricted | — | JSON per record | Full dumps under the confirmed data license |
| Live audio | — | Yes (core product) | Local decoding, can stream out | Not yet. `/feeds` is empty by design. | Provider-authorized node network with eligibility review |
| Call archives | — | Calls product | Local recording | Schema (`call_records`) | Authorized archive with retention and takedown |
| SDRTrunk playlist generation | Indirect | — | Native editor | Yes: v4 XML render, validate, diff, CSV import | Per-county / per-agency selection UI |
| Open source / self-hostable | No | No | Yes (GPL-3.0) | Yes (AGPL-3.0-or-later) | Docker deployment |
| Crawlable SEO pages with structured data | Yes | Yes | — | Yes, with a CI-enforced audit | Editorial reference content |

## UX weaknesses observed † and OpenRadio's response
- Paywalls around downloads and API access → reference data and API are free.
- No visible provenance → source and verification badges on every record, plus a public source registry.
- Fragmented directory, listening and tools → one hierarchy linking region → system → site → talkgroup → playlist.
- Dense data without machine access → OpenAPI spec, JSON per page, llms.txt.

## UI/UX reference direction
Feed discovery and persistent player (Broadcastify pattern). Deep hierarchical reference tables
(RadioReference pattern). Dense live map with synchronized results panel (ADS-B Exchange pattern).
Polished map exploration and mobile layering (Flightradar24 pattern). Dispatch-console density with
clear status colors. Patterns only; no copied assets or layouts. Implemented now: dense tables,
status badges and design tokens in the SSR pages. Planned: React app with shadcn/ui (Radix),
TanStack Table, MapLibre GL, Lucide icons, Storybook, Playwright visual tests.
