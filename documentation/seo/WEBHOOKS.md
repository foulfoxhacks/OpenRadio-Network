# Discoverability webhooks (planned)

Events: `seo.audit.started`, `seo.audit.completed`, `seo.regression.detected`, `seo.indexation.changed`,
`seo.sitemap.updated`, `seo.structured_data.failed`, `seo.broken_links.detected`, `content.published`,
`content.updated`, `content.deindexed`, `release.published`.

Delivery design: per-destination subscriptions with event filters and schedules; JSON payload with
`id`, `type`, `occurred_at`, `data`; `X-OpenRadio-Signature: sha256=<HMAC of body>` with a
per-destination secret; retries with exponential backoff (1m, 5m, 30m, 2h, 12h) then dead-letter;
a delivery log per attempt. Destinations: generic HTTPS, Discord, GitHub repository dispatch.

Today the only producer is CI: `seo-audit` emits the report that `seo.audit.completed` will carry.
