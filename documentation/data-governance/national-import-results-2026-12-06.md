# National import results — 2026-12-06

## Execution

- Workflow: [OpenRadio national data bootstrap (review only)](https://github.com/foulfoxhacks/OpenRadio-Network/actions/runs/47719002791)
- Result: **success**
- Branch: `data/ohio-marcs-county-coverage`
- Commit: `6ad475598402060a4c7189511ae59545b4dc3b42`
- GitHub artifact: `openradio-national-bootstrap-6ad475598402060a4c7189511ae59545b4dc3b42`
- Artifact ID: `16016304406`
- Artifact size: 89,480,368 bytes compressed; 683,807,997 bytes expanded
- Retention: 14 days from 2026-12-06

The artifact contains 11,067 site-ready JSON files, 61 FCC ASR state/territory shards, and review logs/reports. It is a staging artifact; it was not committed as a large Git dataset and was not deployed to production.

## FCC ULS — Land Mobile Private

Source: [FCC ULS complete Land Mobile Private archive](https://data.fcc.gov/download/pub/uls/complete/l_LMpriv.zip)

Dataset date: **2026-12-06**

| Measure | Result |
|---|---:|
| Regions with records | 56 |
| County files | 3,229 |
| Active non-individual entity license records | 358,157 |
| Frequency assignments | 1,701,084 |
| Location records | 623,931 |
| Licenses classified as known trunked service codes | 32,302 |

All service codes in the Land Mobile Private archive are retained for active entity licensees. Individual licensees and FCC personal contact fields are excluded.

### Geographic reconciliation

The first county-name match left 181 unmatched license records. A second pass used [Census TIGER/Line 2025 county-equivalent polygons](https://www2.census.gov/geo/tiger/TIGER2025/COUNTY/tl_2025_us_county.zip) and assigned locations only when a coordinate fell inside exactly one county polygon.

- 135 previously unmatched license records gained at least one county assignment.
- Those records produced 143 county assignments (some licenses span more than one county).
- 54 license records/locations remain unresolved and are retained separately.
- Remaining reasons: 10 records without coordinates; 44 outside current Census county-equivalent polygons.

No county is guessed from a historical name when the coordinate test is inconclusive.

## FCC Antenna Structure Registration

Source: [FCC ASR complete registration archive](https://data.fcc.gov/download/pub/uls/complete/r_tower.zip)

| Measure | Result |
|---|---:|
| Registrations | 198,244 |
| Registrations with coordinates | 198,213 |
| County-resolved registrations | 197,755 |
| County-unresolved registrations | 489 |
| Duplicate registration rows | 0 |
| Malformed RA rows | 0 |
| Malformed CO rows | 0 |

ASR is a separate infrastructure layer, not a complete tower census. Owner/entity names, contacts, phone numbers, email addresses, street addresses, ZIP codes, signatures, and remarks are excluded. No ASR structure is automatically associated with MARCS or another radio system.

## Focused public-safety export

The archive also includes a public-safety-service-code subset, using the service-code set defined by the importer:

| Measure | Result |
|---|---:|
| County-level license records | 105,859 |
| Distinct callsigns | 93,986 |
| Frequency assignments | 502,345 |
| Location records | 193,748 |

Included service codes: `GF`, `GP`, `PW`, `QM`, `SG`, `SL`, `SY`, `YF`, `YP`, `YW`.

The Ohio subset contains 2,888 county-level public-safety license records and 9,823 frequency assignments. Clark County has 33 county-level records; Greene County has 41. These are FCC licensing records, not confirmation that every frequency is currently active or belongs to MARCS.

## Ohio State of Ohio license-holder candidate export

A separate export includes FCC ULS records whose licensee is `OHIO, STATE OF` or `OHIO STATE OF`:

- 738 county-level records
- 564 distinct callsigns
- 4,238 frequency assignments
- 1,161 location records

This is a license-holder candidate set only. It is **not** an assertion that every record is a MARCS site, channel, or active system asset. Each record retains its FCC callsign, service code, location, and frequency assignments.

The attempted download of the Ohio DAS FY26 HVAC site workbook was unavailable. No site records were fabricated from the aggregate “300+ tower sites” statement or from unrelated antenna registrations.

## What this import does not establish

- FCC license status does not prove current on-air use.
- A frequency assignment does not prove a control-channel role.
- FCC ULS does not provide P25 talkgroup IDs or a complete trunked-system topology.
- An FCC ASR registration does not prove that a structure carries public-safety radio.
- A statewide system's presence in a county does not prove the absence of independent county or municipal systems.

## Data rights and publication status

Only official FCC and Census public datasets were used in this build. No RadioReference or Broadcastify directory tables, talkgroup lists, or audio were copied into the artifact. Those sources remain blocked by the repository's source policy until a written license permits the intended acquisition, storage, and redistribution.

At the time this staging run completed on 2026-12-06, the artifact had not been published to production. The subsequent production release is recorded below.

## Production publication — 2026-12-07

After PR [#22](https://github.com/foulfoxhacks/OpenRadio-Network/pull/22) was merged, the production workflow [47832401489](https://github.com/foulfoxhacks/OpenRadio-Network/actions/runs/47832401489) rebuilt the FCC ULS dataset from the official FCC archive, deployed the `openradio-data` static-data Worker, and deployed the OpenRadio site Worker.

The production build reported:

| Measure | Result |
|---|---:|
| County files | 3,227 |
| County-level licence entries | 358,015 |
| Frequency rows | 1,700,356 |
| Derived data files | 11,065 |
| Unmatched licence entries retained by importer | 181 |

All production smoke-test routes returned HTTP 200: health, homepage, Ohio directory, systems API, main sitemap, national licence sitemap, and a licence detail page. IndexNow accepted 3,333 URLs with HTTP 200.

### Reconciliation follow-up

The first production release did not yet run the Census TIGER/Line point-in-polygon reconciliation used by the staging bootstrap. The 181 unmatched records were retained in the runner's unmatched file but were not included in county indexes. The production workflow is being updated to apply the same strict resolver before deriving public indexes: only a unique county-polygon match is assigned; ambiguous, missing-coordinate, and outside-polygon records remain unresolved.

### Publication boundaries

- FCC ULS county-level licence indexes are published through `openradio-data`.
- The 61 FCC ASR state/territory shards remain review-only; they are not yet exposed through the public directory.
- The Ohio DAS HVAC workbook was unavailable, so no candidate site rows were fabricated or published.
- No RadioReference or Broadcastify directory data, talkgroups, or audio were copied or published.
- FCC licence records do not establish current on-air use, control-channel roles, talkgroup IDs, or radio-system topology.
