# Indexation monitoring (planned: Discoverability Center)

Metrics must keep these states separate and never present one as another:
`eligible` (in our sitemap) → `submitted` → `discovered` → `crawled` → `indexed` / `excluded` / `unknown`.
Indexation rate = indexed eligible URLs ÷ submitted eligible URLs, per sitemap group.

Data sources: our sitemap (eligible), Google Search Console URL Inspection + Sitemaps APIs,
Bing Webmaster Tools API. Observed data and estimates are labelled separately in reports.

Implemented today: the eligible set (`seo::eligible_urls`) and the CI audit report
(`seo-audit --json`), uploaded as a build artifact on every run. Everything else in this file needs a
deployed domain and API credentials (see `SEARCH-INTEGRATIONS.md`).
