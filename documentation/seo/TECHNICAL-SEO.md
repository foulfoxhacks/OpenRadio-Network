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

## Page metadata and search UX

- Indexable pages explicitly emit `robots: index,follow,max-image-preview:large`; thin pages keep
  `noindex,follow`. The site-wide `robots.txt` remains the authoritative crawler access policy.
- The homepage has one prominent hero search. The search-results page has one query form. Other
  directory pages retain the global header search; the homepage and results page do not render a
  duplicate header form.
- Titles and descriptions describe the actual Ohio-pilot-first, source-cited directory and its FCC
  licence records, radio systems, frequencies, talkgroups, open API and SDRTrunk tools. Do not claim
  complete verified coverage where the underlying data is still unassessed.
- The obsolete `meta keywords` tag is intentionally omitted. Descriptive content, titles, headings,
  source attribution, crawlable links and structured data are the meaningful signals.

## Social previews and brand assets

- `/assets/brand/logo-mark.svg` is the square emblem used in the header, favicon, Apple touch icon
  and Organization logo.
- `/assets/brand/og-card.svg` is a 1200×630 image with the complete OpenRadio wordmark. It is emitted
  as absolute `og:image` and `twitter:image` URLs with MIME type, dimensions and alt text.
- The two images are embedded in the Cloudflare Worker at build time and served from the same-origin
  asset route; the Worker must not depend on a local filesystem.

## Security headers
`nosniff`, strict referrer policy, CSP (`default-src 'none'` for HTML, same-origin for XML so the
sitemap XSL loads). No inline scripts except JSON-LD data blocks (not executed).
