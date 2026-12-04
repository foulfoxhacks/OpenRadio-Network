# Ohio pilot inventory

| Item | State on 2026-12-03 |
|---|---|
| Counties inventoried | 88 of 88 (US Census names + FIPS 39001–39175) |
| Counties assessed | 0 — every county is `not_assessed`, with statewide-system presence and independent systems `unknown` |
| Systems | 1 seed record: MARCS-IP (statewide P25, Ohio DAS), with system-level verification from the DAS network summary and MARCS policy MPP-14 §3 |
| Sites / frequencies / talkgroups | 0 published — none are added without a permitted source |

## Assessment procedure (per county)
1. Statewide system (MARCS-IP) participation, from official Ohio DAS publications.
2. Independently operated systems, from FCC ULS records (connector planned) and official county documents.
3. Sites, frequencies and talkgroups, only from permitted sources, each with provenance.
4. Participating agencies; public feeds (none until OpenRadio Live exists).
5. Set `assessment.status`, both presence fields, `notes` and `assessed_at` in
   `data/seed/regions/us-oh/counties.json`. The county page then becomes indexable automatically.

Never claim a county has an independent system, or that a talkgroup is monitorable, without a source.
