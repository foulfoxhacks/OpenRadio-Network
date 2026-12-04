# Ohio pilot inventory

| Item | State on 2026-12-04 |
|---|---|
| Counties inventoried | 88 of 88 (US Census names + FIPS 39001–39175) |
| Counties assessed | 2 assessed (Cuyahoga, Summit), 3 in progress (Franklin, Hamilton, Montgomery), 83 `not_assessed`; each assessment cites the county or sheriff page it rests on |
| Systems | 1 seed record: MARCS-IP (statewide P25, Ohio DAS), with system-level verification from the DAS network summary and MARCS policy MPP-14 §3 |
| Sites / frequencies / talkgroups | 0 published — none are added without a permitted source |

## Assessment procedure (per county)
1. Statewide system (MARCS-IP) participation, from official Ohio DAS publications.
2. Independently operated systems, from FCC ULS records (connector planned) and official county documents.
3. Sites, frequencies and talkgroups, only from permitted sources, each with provenance.
4. Participating agencies; public feeds (none until OpenRadio Live exists).
5. Set `assessment.status`, both presence fields, `notes`, `assessed_at` and `sources` (at least one
   publicly exposable source, normally `oh-local-gov` with the page URL; the loader rejects an
   assessment without one) in
   `data/seed/regions/us-oh/counties.json`. The county page then becomes indexable automatically.

Never claim a county has an independent system, or that a talkgroup is monitorable, without a source.

## Research log

- 2026-12-04: largest counties checked against official county and sheriff pages only. Hobbyist
  scanner sites and RadioReference were not used. Unresolved: Lucas (no official county page found),
  Butler (sheriff's BRICS site has an untrusted TLS certificate, so it could not be read), Stark,
  Lorain and Warren (news coverage only, no official page yet). News reports are leads, not sources.
