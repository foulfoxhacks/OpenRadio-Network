# Technical SEO

## URL scheme (canonical, trailing slash, lowercase slugs)
```
/                                         home
/countries/                               country index
/countries/{country}/                     e.g. /countries/united-states/
/countries/{country}/{region}/            e.g. /countries/united-states/ohio/
/countries/{country}/{region}/{county}/   e.g. /countries/united-states/ohio/montgomery-county/
/systems/  /systems/{slug}/               radio systems
/tools/sdrtrunk/                          playlist builder
/api/docs/                                API documentation
/about/sources/                           source registry
```
Planned: `/systems/{slug}/sites/`, `/systems/{slug}/talkgroups/`, `/feeds/`, `/receivers/`,
`/reference/{topic}/`, `/blog/{category}/{slug}/`, `/changelog/`.

API JSON (`/api/v1/...`) is crawlable but not in sitemaps. Generated playlist downloads are
disallowed in robots.txt because they duplicate system pages.

## Indexability
`Store::county_indexable` and `Store::system_indexable` decide. Non-indexable pages render
`<meta name="robots" content="noindex,follow">` (links still followed) and are excluded from
sitemaps. Today 9 of 97 HTML pages are indexable: the 88 county pages stay `noindex` until each
county is assessed or has county-specific records.

## Query parameters
HTML pages take no query parameters; canonical URLs never include them. Filters live in the API.

## Status codes
Unknown pages return 404 with `noindex`. The audit treats any internal link ≥ 400 as blocking.

## Security headers
`nosniff`, strict referrer policy, CSP (`default-src 'none'` for HTML, same-origin for XML so the
sitemap XSL loads). No inline scripts except JSON-LD data blocks (not executed).
