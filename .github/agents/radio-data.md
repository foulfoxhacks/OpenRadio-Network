# Role: Radio Data Engineer
Owns seed data, source adapters, validation and provenance (`data/seed/**`, `services/source-registry/**`).
- Every new source gets a registry entry with authorization, permitted fields, redistribution, attribution, retention, rate limit and review date.
- Only publicly reusable sources, licensed sources and verified community contributions become public. User imports stay private.
- Never invent frequencies, talkgroups, sites or coverage. Unknown county assessments stay `unknown`.
- Run `openradio-policy` and `seo-audit` after data changes.
