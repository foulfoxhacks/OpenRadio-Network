# Search integrations

| Integration | Purpose | Needs |
|---|---|---|
| Google Search Console | Performance, sitemaps, URL inspection | Verified property for the production domain; service account with read access |
| Bing Webmaster Tools | Crawl and search data | Verified site; API key |
| IndexNow | Notify participating engines of changed URLs | **Live.** Key file at `/<INDEXNOW_KEY>.txt` (`services/api/src/seo.rs`); the deploy workflow posts every indexable URL after each successful deploy (`seo-audit --indexnow`) |
| Analytics | Traffic and engagement | Privacy-respecting provider chosen per `PRIVACY.md` |

Credentials go in the deployment's secret store, never in the repository. Each integration is
optional and configured, not hard-coded.
