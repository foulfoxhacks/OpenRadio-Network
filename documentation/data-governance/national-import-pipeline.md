# National state-by-state import pipeline

## Purpose

Build a repeatable, source-aware ingestion process for all 50 US states, the
District of Columbia, and supported US territories. Imports must be
reproducible, resumable, reviewable, and isolated from production publishing.

This is a multi-source program, not a single bulk copy. Each dataset must retain
its source, acquisition date, license/authorization basis, permitted fields,
and verification state.

## First executable source: FCC ULS

The manual GitHub Actions workflow
`.github/workflows/fcc-uls-state-import.yml` runs the `openradio-uls`
importer against the FCC's official Land Mobile Private public-access dataset.
The importer includes industrial/business, public-safety, and other service
codes in that archive where the license is active and the licensee is an
entity rather than an individual.

The existing deployment workflow already invokes `openradio-uls` with
`--state ALL` to build the national FCC license dataset during deployment.
This new manual workflow is a separate, non-publishing path for running one
state or all configured regions and reviewing the resulting artifact before
any canonical-data or production change.

Run it from **Actions → FCC ULS state-by-state import → Run workflow**:

- Enter `OH` (or another two-letter state/territory code) for one region.
- Enter `ALL` to process every configured region in `data/seed/regions`.
- Download the resulting `fcc-uls-<state>-<date>` artifact for review.

The workflow runs the importer tests and writes county-level JSON under
`licenses/us-<state>/`, plus an import summary and execution log. Artifacts
are retained for 14 days. It does not commit data, modify the seed dataset,
deploy the site, or change production.

### What this source contains

The importer reads the FCC ULS Land Mobile Private archive (`l_LMpriv.zip`)
across **all service codes in that archive**, not only public-safety codes. It
retains active entity licensees and excludes individual licensees and contact
fields. It associates licensees, callsigns, locations, coordinates, frequency
assignments, emission designators, service codes, grant dates, and expiration
dates with county files. Trunked classification is based only on known FCC
service codes whose definitions explicitly identify trunked operation; an
unrecognized service code is retained but is not asserted to be trunked.

FCC licensing data is not a verified radio-system directory. A license or
frequency assignment does not, by itself, prove that a frequency is currently
used, is a trunked control channel, belongs to a particular talkgroup, or is
part of a particular system/site topology.

### County-name reconciliation

The national importer first matches FCC ULS location county names against the
current Census county-equivalent seed. It does not discard unmatched records:
they are retained in `unmatched-licenses.json` outside the site-ready county
indexes. The staging bootstrap then uses
`tools/uls/resolve_unmatched.py` with the Census TIGER/Line 2025 US county
polygons to assign an unmatched location only when its FCC coordinates fall
inside exactly one current county-equivalent polygon.

This handles historical county-name changes and splits without guessing from
old names. Offshore Gulf locations, outlying islands, missing coordinates, and
boundary-ambiguous points remain in the unmatched review file. The resolution
report records source geography, destination FIPS/county, and unresolved
reasons. The point-in-polygon result is a geographic assignment only; it does
not prove radio operation or system affiliation.

## Additional data required for a complete directory

Each of these datasets needs its own permitted source adapter and validation:

| Dataset | Preferred source class | Required checks |
|---|---|---|
| Statewide radio systems | Official state agency publications; licensed sources | Operator, system name, scope, protocol, current status, citations |
| Independent county/city systems | Official county, city, sheriff, fire/EMS or communications publications | Jurisdiction, operator, system relationships, current status |
| Sites and transmitters | Official public technical publications or licensed sources | Stable site identity, coordinates, county, source date |
| Control channels and site frequencies | Official technical publications or licensed sources | Frequency validation, site association, active/alternate designation |
| Talkgroups and alpha tags | Official published lists, licensed sources, or independently contributed data | Decimal ID, tag, agency, category, encryption status, provenance |
| Agencies and departments | Official agency directories and public records | Canonical name, jurisdiction, aliases, parent agency |
| Geographic associations | Census TIGER/Line and other open government geography | FIPS, county equivalents, places, boundary version |
| FCC license records | FCC ULS public-access bulk files | Service eligibility, license status, location and frequency mapping |

## State-by-state process

1. Inventory official statewide sources and source-specific terms.
2. Inventory county and municipal sources for each county equivalent.
3. Import permitted FCC ULS records for the state.
4. Normalize system, site, frequency, agency, and talkgroup records without
   inferring missing relationships.
5. Match records to Census geography and preserve unresolved matches.
6. Run schema, duplicate, range, provenance, and source-policy validation.
7. Produce a state report showing imported, verified, conflicting, missing,
   and not-yet-assessed records.
8. Review the staged output before any canonical dataset or production change.
9. Record the source review date and repeat on the source's documented cadence.

Do not mark a county or state complete because its FCC license records were
imported. Completeness is assessed independently for systems, sites,
frequencies, talkgroups, agencies, and provenance.

## RadioReference restriction

The standard RadioReference developer API is intended for scanner-programming
integrations where each end user authenticates with their own active premium
subscription. It is not permission to build a replacement directory or pool
credentials. OpenRadio's directory-replacement use case requires a separate
license agreement that expressly covers the proposed acquisition, storage,
and redistribution.

Until the source registry records that grant and its scope, the
`radioreference-api` connector must remain rejected. Do not put RadioReference
credentials in workflow files, logs, artifacts, or shared automation. A
successful authentication check does not authorize a bulk import.

## Publication gates

- A source must pass `services/source-registry` policy checks.
- Every public record must carry source provenance and an allowed
  redistribution basis.
- Conflicts are retained for review; existing verified records are not silently
  overwritten.
- Unverified, disputed, restricted, or private-import data is not published.
- Production publishing remains a separate, explicitly reviewed operation.


## Ohio MARCS site-list extraction

The Ohio DAS FY26 HVAC procurement attachment
[`FY26_HVAC_Site_list.xlsx`](https://govtribe.com/file/government-file/fy26-hvac-site-list-dot-xlsx)
is a public procurement attachment for MARCS remote communications locations.
Its source text identifies site name, county, site number, latitude, longitude,
and ODOT district fields. The attachment also contains HVAC equipment and
contracting fields that are **not** relevant to the radio directory.

`tools/marcs-sites/import_xlsx.py` reads only the six geographic/site
columns. It does not extract manufacturer, HVAC model, serial number, costs,
employee names, contact notes, or maintenance comments. It deduplicates
multiple equipment rows by site number, validates coordinates against broad
Ohio bounds, resolves county names against the Census seed, and flags conflicts
or missing coordinates for review.

The first acquisition run writes a review artifact, not production seed data.
The workbook is not retained in the artifact. The candidate list represents
locations in a maintenance procurement attachment; it is not claimed to be an
exhaustive inventory of every MARCS tower or an operational status report.


## FCC Antenna Structure Registration (ASR) infrastructure layer

The FCC's complete ASR registration archive is available as
[`r_tower.zip`](https://data.fcc.gov/download/pub/uls/complete/r_tower.zip).
The FCC public notice describes the downloadable ASR files as pipe-delimited
records and identifies the registration and coordinate tables. The current
bootstrap importer reads only the `RA` (registration) and `CO` (coordinate)
records.

`tools/asr/import_asr.py` keeps registration number, file number, city/state,
county FIPS, DMS-converted coordinates, structure heights, structure type,
status, construction/dismantling dates, and FAA study number. It deliberately
excludes owner/entity names, contacts, phone numbers, email addresses, street
addresses, ZIP codes, signatures, and remarks.

ASR is a separate infrastructure layer. Part 17 registration applies to
structures meeting FCC registration criteria; it is not a complete census of
all radio towers. An ASR record does not establish that a structure carries
public-safety radio, MARCS, or any other particular radio system. Keep ASR
structures separate from radio-system sites and use proximity only to propose
a candidate match for independent verification. The bootstrap writes ASR
shards to a review artifact; it does not publish them to production.


## Latest completed staging run

See [National import results — 2026-12-06](national-import-results-2026-12-06.md) for the successful national FCC ULS and ASR build, county reconciliation results, focused Ohio exports, artifact details, and publication limitations. The run remains review-only; no production deployment or canonical seed replacement occurred.
