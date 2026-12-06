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


## Homepage metadata and social previews

The homepage title is `US Radio Systems, Frequencies & Talkgroups · Open-Radio Network`.
Its description names the actual public dataset and navigation model: US public-safety radio systems, FCC licences, frequencies, trunked sites, talkgroups, state/county browsing, source citations and the free API. Avoid claims of complete verified county coverage while county assessments remain in progress.

Indexable pages explicitly declare `index,follow,max-image-preview:large`; thin pages keep `noindex,follow`. A missing robots meta tag would default to index/follow, but explicit output makes the policy auditable.

The shared WebSite JSON-LD includes a SearchAction for the directory's `/search/?q=` endpoint. Open Graph and X cards use the branded 1200×630 social card, descriptive image alt text, locale, dimensions and content type. The header uses the separate square logo mark and favicon. The homepage uses one primary hero search; the compact header search remains available on interior pages.

Do not add a `meta keywords` tag to satisfy SEO audit extensions: major search engines do not use it for ranking. Likewise, an anchor `title` attribute is not a substitute for meaningful visible link text and is not required on every link. Prefer descriptive link labels and accessible names over repetitive title attributes.
