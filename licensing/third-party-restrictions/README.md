# Third-party restrictions register

Enforced in code: `RESTRICTED_DOMAINS` in `services/source-registry/src/lib.rs` rejects any source whose
homepage is on these domains unless a written license is recorded as `granted`.

| Service | Domains | Restriction summary (paraphrased) | Terms read | Status |
|---|---|---|---|---|
| RadioReference | radioreference.com | No use of database tables, data or schema beyond private non-commercial viewing without a prior written license. No AI/ML use without a license. | 2026-12-03 (terms dated 2024-04-06) | Not licensed — do not ingest |
| Broadcastify | broadcastify.com, bcfy.io | Programmatic access, scraping, AI/ML use, relay or re-streaming all need an advance commercial license. Premium is personal listening only. | 2026-12-03 (terms dated 2026-07-22) | Not licensed — do not integrate |

Changes to this file need human approval (`.openradio/permissions.json`). Re-read terms at least yearly;
`openradio-policy` rejects any registry entry whose `last_policy_review` is older than 365 days.
