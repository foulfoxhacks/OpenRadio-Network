# Structured data

Every page emits one JSON-LD `@graph` (see `web::render`):

| Node | When | Key properties |
|---|---|---|
| `Organization` `#publisher` | always | name FoulFoxHacks, url, sameAs repo |
| `WebSite` `#website` | always | publisher, branded social image, `SearchAction` targeting the public directory search |
| `WebPage` | always | name, description, isPartOf, publisher, breadcrumb, dateModified (when known) |
| `BreadcrumbList` | always | mirrors the visible breadcrumb |
| `Country` | country pages | name, identifier (ISO 3166-1) |
| `AdministrativeArea` | region and county pages | name, identifier (ISO 3166-2 / FIPS), containedInPlace |
| `Dataset` | system pages | name, description, identifier, creator, dateModified, spatialCoverage, isAccessibleForFree, JSON distribution |
| `SoftwareApplication` | /tools/sdrtrunk/ | free offer |
| `TechArticle` | /api/docs/ | author |

Rules: null properties are dropped; `</` is escaped inside the script; no `license` is claimed on
datasets until the project's data license (proposed ODbL, `LICENSES/DATA.md`) is confirmed.
Radio-specific entities (system → site → frequency/talkgroup) have no Schema.org type; their
stable identifiers are the system `id`, site `id` and `{system}:{decimal}` talkgroup keys.
