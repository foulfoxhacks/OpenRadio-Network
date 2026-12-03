# Content strategy

1. **Reference pages first.** Region inventories and system pages, generated from verified data.
2. **Index only what helps.** A county page becomes indexable once it is assessed or has
   county-specific records; empty pages are never padded with generic text.
3. **Answer-first summaries** built from stored facts only.
4. **Editorial content (planned):** `/reference/{topic}/` (e.g. P25 trunking basics, SDRTrunk setup)
   and a categorized blog/changelog: product announcements, engineering, radio education,
   data and coverage updates, community and receivers, API releases, security advisories,
   release notes. Each category gets its own archive, metadata and sitemap group.
5. **Freshness:** `dateModified` and sitemap `lastmod` come from provenance dates, never from build time.
