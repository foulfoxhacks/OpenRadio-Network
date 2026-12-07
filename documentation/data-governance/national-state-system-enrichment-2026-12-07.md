# National state-system enrichment — 2026-12-07

This change adds six state-operated or state-coordinated radio/interoperability systems using official state-government sources.

| Region | System | Evidence recorded |
|---|---|---|
| Arizona | DEMA Radio Network | VHF; nine mountain-top repeater sites linked by microwave; statewide emergency-alert and National Guard use |
| Hawaiʻi | HIWIN | Statewide LMR network; official sources describe 45+ remote radio facilities |
| Maine | State Government Radio Operations | State public-safety/public-service radio operations and local-partner interoperability |
| Montana | Statewide Public Safety Communications System | 2024 state report records 74 tower sites and 15 dispatch centers |
| Nevada | Nevada Shared Radio System | NDOT confirms 75+ radio towers and public-safety users |
| Vermont | VCOMM | VHF/UHF statewide interoperability system linked to two state dispatch centers |
| Ohio | Summit County–Akron 800 MHz Regional Radio System | Ten-site, 25-channel P25 simulcast network; independently operated and linked to MARCS |
| Ohio | Greater Cleveland Radio Communications Network | City-operated 800 MHz regional network serving Cleveland agencies and outside entities |
| Ohio | Parma System | County-confirmed local system; technical details not published in the cited source |
| Ohio | Lucas County 800 MHz Public Safety Radio System | Countywide 800 MHz system used by fire/rescue departments and extending to outside agencies |

## Publication and accuracy rules

- The six records contain system-level facts only. No site rows, coordinates, talkgroups, control channels, county coverage, or agency affiliations were invented from aggregate descriptions.
- Sites, talkgroups, and counties remain empty where the cited official source does not provide a sufficiently precise list.
- Nevada's protocol remains unknown; an ongoing P25 upgrade is not treated as proof that all deployed regions have completed migration.
- VCOMM is described as an interoperability layer, not as a replacement for Vermont's local radio networks.
- SCA8RRS is kept separate from MARCS even though it is a Tier 4 partner. GCRCN and the Parma System are listed only at the level supported by county/city sources; no site or talkgroup details are fabricated.
- The national FCC ULS data remains a separate licensing dataset. FCC frequency assignments do not prove system membership, control-channel use, or talkgroup identity.
- RadioReference remains blocked for public bulk acquisition and redistribution pending a written license. Private API access alone is not publication permission.
- Broadcastify directory and audio data remain excluded.

## Remaining work

1. Obtain current official site inventories and talkgroup plans where agencies publish them.
2. Add county-level assessments only when a cited source establishes the relevant system presence or absence.
3. Reconcile production ULS county-label misses through the separate Census resolver PR.
4. Keep FCC ASR structures separate from radio-system sites unless a source directly establishes the association.
