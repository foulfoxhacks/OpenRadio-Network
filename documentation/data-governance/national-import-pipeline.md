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
`.github/workflows/fcc-uls-state-import.yml` runs the existing
`openradio-uls` importer against the FCC's official Land Mobile Private
public-access dataset.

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

The current importer selects active public-safety land-mobile license records
from FCC ULS. It associates licensees, callsigns, locations, coordinates,
frequency assignments, emission designators, service codes, grant dates, and
expiration dates with county files. Individual licensees and non-public-safety
service classes are excluded.

FCC licensing data is not a verified radio-system directory. A license or
frequency assignment does not, by itself, prove that a frequency is currently
used, is a trunked control channel, belongs to a particular talkgroup, or is
part of a particular system/site topology.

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
