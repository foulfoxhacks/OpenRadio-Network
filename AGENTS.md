# AGENTS.md — instructions for every coding agent working on OpenRadio-Network

This file applies to every automated or human-driven agent session. The OAES orchestrator
(`.github/agents/orchestrator.md`) and role files in `.github/agents/` add role-specific rules.

## Project in one paragraph
OpenRadio is a free, community-run alternative to paywalled radio reference and scanner-listening
services: a radio systems directory with provenance, a free read-only API, SDRTrunk playlist tools,
and (later) an independently operated, provider-authorized live feed network. Ohio is the pilot
region; the data model is international from day one.

## What exists (verify before relying on it)
| Path | What it is |
|---|---|
| `packages/radio-schema` (`openradio-types`) | Domain types: integer-Hz frequencies, talkgroups, provenance, geography |
| `packages/sdrtrunk` | SDRTrunk v4 playlist render / validate / CSV import / diff (format checked against SDRTrunk v1.0.0 source) |
| `services/source-registry` (`openradio-policy`) | Source acquisition policy engine + `openradio-policy` CLI |
| `services/api` (`openradio-api`) | axum API, server-rendered pages, sitemaps, llms.txt, `seo-audit` binary |
| `data/seed/` | Seed data: geography, systems, source registry |
| `data/schemas/migrations/` | PostgreSQL + PostGIS schema (CI applies and rolls back) |
| `tools/oaes` | This engineering system: intake, lifecycle, gates, agent runs, reports |

Anything else described in `README.md` is a plan, not an implementation.

## Commands
```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -p openradio-policy -- data/seed/sources/registry.json
cargo run -p openradio-api --bin seo-audit
cargo run -p oaes -- check
cargo run -p openradio-api            # serves http://127.0.0.1:8080
```

## Non-negotiable rules
1. Inspect the code before changing it. Never assume a feature exists.
2. Preserve working functionality. Do not rewrite modules without a recorded reason.
3. Never claim a test passed unless you ran it and saw it pass. Paste real output.
4. Never fabricate radio data, citations, coverage, feed availability, API compatibility or permissions.
   Unknown stays `unknown`; unverified stays `unverified`.
5. Never scrape, bulk-copy or republish RadioReference, Broadcastify or any restricted source, and
   never circumvent paywalls, logins, CAPTCHAs or rate limits. New sources go in
   `data/seed/sources/registry.json` and must pass `openradio-policy`.
6. Every public record needs provenance. Never merge conflicting observations away.
7. No secrets, credentials, personal data or precise private receiver locations in code, fixtures, logs or prompts.
8. Never weaken a test, lint, policy, audit or security control to make a build pass.
9. Never push, merge, approve your own work, or edit protected paths (`.openradio/permissions.json`)
   without the required human approval.
10. Public-facing changes must keep `seo-audit` at zero blocking findings
    (`documentation/standards/SEO-AEO-GEO-REQUIREMENTS.md`).
11. Keep code compact and idiomatic. No empty placeholder modules reported as features.

## Definition of done
Implementation present · relevant tests and builds run and passing · security and licensing
considered · independent review done · docs updated · limitations disclosed · handoff report
written to `engineering/HANDOFFS/<task-id>.md` using `engineering/HANDOFFS/TEMPLATE.md`.
