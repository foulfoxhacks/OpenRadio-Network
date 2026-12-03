# Geographic SEO

- Hierarchy: country (ISO 3166-1) → region (ISO 3166-2; local term in `kind`: state, province…) →
  second-level division (`kind`: county, parish, borough…) → municipality (schema ready, pages planned).
- Slugs include the local division term (`montgomery-county`) so other countries' conventions fit.
- The API accepts `region=US-OH`, `state=OH`, and county slug, name or FIPS.
- Ohio is the pilot: all 88 counties are inventoried (Census FIPS) and start `not_assessed`.
  Region pages state plainly that unassessed counties are not claimed to have or lack any system.
- Adding a country/region needs only data files (`data/seed/countries`, `data/seed/regions/<code>/`).
