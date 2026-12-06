# Ohio pilot inventory

| Item | State on 2026-12-06 |
|---|---|
| Counties inventoried | 88 of 88 (US Census names + FIPS 39001–39175) |
| Counties assessed | 2 assessed (Cuyahoga, Summit); 86 in progress; 0 not started. Ohio EMA confirms MARCS statewide-system presence in all 88 counties; the remaining work is county-specific independent-system and technical-detail research. |
| Systems | 1 published statewide system record: MARCS-IP (Ohio DAS, P25). The system is now associated with all 88 county slugs using Ohio EMA's 2026 EOP statement. |
| Sites / frequencies / talkgroups | 0 published for MARCS-IP. The official pages reviewed establish aggregate site counts and statewide interoperability, but do not provide a current, complete per-site frequency roster or a complete decimal talkgroup export. |

## Assessment procedure (per county)

1. Statewide system presence, from official Ohio DAS and Ohio EMA publications.
2. Independently operated systems, from official county, city, sheriff, fire/EMS or communications publications.
3. Sites, frequencies and talkgroups, only from permitted official technical publications, independently contributed records, or licensed sources with redistribution rights.
4. Participating agencies and public feeds (none until OpenRadio Live exists).
5. Preserve `assessment.status`, both presence fields, `notes`, `sources` (at least one publicly exposable source), and `assessed_at` only when the full county assessment is complete.

A statewide-system presence finding does not prove that a county has no independent system. Do not mark a county fully assessed until the independent-system question and available technical details have been checked.

## Confirmed statewide coverage

- 2026-12-06: Ohio EMA's *Ohio Emergency Operations Plan*, ESF-2, page 6, states that MARCS is currently in use in all 88 Ohio counties. This is recorded as statewide-system presence for each county. Counties without a completed independent-system review remain `in_progress`.
- The Ohio DAS MARCS page describes a statewide 700/800 MHz trunked radio and data network. Its Helpdesk page says the NOC monitors 300+ tower sites. That is an aggregate count, not a site roster; no individual site names, coordinates or frequencies are derived from it.
- The official Ohio EMA Technical Communications page reports communications-device maintenance at 459 sites statewide. This is not treated as a MARCS site inventory because the page does not establish that all 459 are MARCS tower sites.

## Site-inventory source identified (not yet imported)

- The 2025 `FY26_HVAC_Site_list.xlsx` attachment for Ohio DAS solicitation `SRC0000030785` is publicly indexed at [GovTribe's file mirror](https://govtribe.com/file/government-file/fy26-hvac-site-list-dot-xlsx). It was posted 2025-05-13 and exposes structured site name, county, site number, latitude and longitude fields alongside HVAC-maintenance fields.
- Treat this as a **partial MARCS maintenance-site inventory**, not an exhaustive list of all radio sites. Import only site name, site number, county and valid coordinates. Do not copy HVAC models, serial numbers, costs, contractor notes or other maintenance details.
- Multiple HVAC-unit rows may share one radio site number. Deduplicate by site number; preserve one site record and its valid coordinate pair. Exclude proposed/relocation entries, unresolved out-of-state locations, rows with no stable site number, and coordinate conflicts until checked against the original.
- The original OhioBuys attachment has not been retrieved in this session; only the search-indexed mirror text is accessible. Do not bulk-ingest partial search snippets. Obtain the original XLSX from the Ohio procurement record before completing the full site table.
- The official 2021 Ohio DAS MARCS tower map is useful for historical name/status cross-checking but does not supply a current machine-readable site roster or reliable coordinates.
- A public MWCD ArcGIS layer titled `MARCS Towers` was also found, but it is a third-party regional GIS layer last edited in 2020. Use only as a cross-check, not as the primary source of current MARCS locations.

## Technical-data source review

- The Ohio SIEC *MARCS Pursuit Talkgroups* SOP publishes eight regional pursuit talkgroup labels and hex IDs for two radio-platform generations. The approval date field is blank, so these entries are not published as current talkgroups until their status and decimal IDs are independently confirmed.
- The Ohio DAS Helpdesk page names the statewide `XHELPDESK` talkgroup but does not publish its decimal ID. It is not inserted into the numeric talkgroup table without that ID.
- The Ohio DAS public pages reviewed do not enumerate a complete current site list, site coordinates, control channels, or a complete talkgroup export. Do not infer these from FCC license frequencies or aggregate tower counts.
- RadioReference's current developer API guidance says the standard API is not for a replacement directory; this use case requires a separate paid license that expressly covers acquisition, storage and redistribution. The source registry therefore continues to reject RadioReference acquisition until a written grant is recorded. A successful login is not a data license.

## Previously assessed counties and open work

- Cuyahoga: MARCS, GCRCN and the Parma system are identified by the county's Office of Emergency Management. Technical details for GCRCN and Parma remain incomplete.
- Summit: the county/city Akron 800 MHz regional system is documented as a local P25 system connected to MARCS as a Tier 4 partner.
- Franklin: the county's former radio system merged into MARCS in 2021; confirm whether any agencies still operate separate systems.
- Hamilton: historical county and Cincinnati simulcast systems are documented; current status and MARCS relationship remain unresolved.
- Montgomery: the Sheriff's Office describes an 800 MHz system; its MARCS relationship and detailed system/site data remain unresolved.
- The other 83 counties now have cited MARCS statewide-presence evidence but still need county-specific independent-system research.

## Research log

- 2026-12-04: Cuyahoga and Summit assessed; Franklin, Hamilton and Montgomery in progress. Other Ohio counties not yet assessed.
- 2026-12-06: Added the Ohio EMA ESF-2 statewide-use finding to all 88 county records and associated the MARCS-IP system with all 88 county slugs. This advances the statewide-presence dimension only; it does not complete local-system, site, frequency or talkgroup research.
