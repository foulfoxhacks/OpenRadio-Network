# OAES and platform foundation — implementation report

Date: 2026-12-03 · Branch: `oaes/foundation` · Author: Claude Code agent session for FoulFoxHacks.

## 1. Initial audit (before changes)
The repository held only the policy pack (README, LICENSE AGPL-3.0-or-later, 17 policy documents and 3
GitHub config files at the root). It had no code, workflows, tests or build configuration, and no existing
automation to duplicate. An earlier local draft of this work was lost before it was committed, so it was
rebuilt in this session.

## 2. Status by category

### Implemented and tested (local runs on 2026-12-03)
| Component | Evidence |
|---|---|
| `openradio-types`: integer-Hz frequencies, talkgroups, provenance, geography, county matching | 5 unit tests |
| `openradio-policy`: source policy engine (scrape ban, restricted domains, license-class checks, private user imports, review freshness, field allow-list), plus a CLI | 9 unit tests; CLI admits 5 sources and rejects RadioReference and Broadcastify as expected |
| `openradio-sdrtrunk`: v4 XML render, validate (accepts SDRTrunk-written variants), CSV import, duplicate detection, diff | 5 tests, including a golden file |
| `openradio-api`: policy-filtered store, 18 API routes, OpenAPI 3.1, SSR pages, sitemaps + XSL, robots, llms.txt / llms-full.txt | 10 integration tests; live smoke test on :18080 returned 200 for health, API, pages, sitemap, llms.txt |
| `seo-audit`: release-blocking discoverability audit | Seed site: 190 URLs fetched, 97 HTML pages, 9 indexable, 1707 links checked, **0 blocking findings**; a test proves it detects 10 violation types |
| `oaes`: config validation, documentation-drift check, intake/classification, lifecycle with repair limit, gate and approval planning, spec embed/recover, status report, handoff validation | 4 unit + 9 integration tests |
| `oaes run`: worktree isolation, concurrency lock, provider execution with timeout, gates with secrets scrubbed, bounded repair → blocked, commit of run log | Integration tests with a fake provider in a temporary git repo: success, repair exhaustion, missing secret |
| End-to-end CLI intake on a sample issue event | Labels `oaes, oaes:status/specified, oaes:class/standard, area:radio-data`; recovered task byte-identical |
| Code quality | `cargo fmt --check` clean; `cargo clippy --all-targets -D warnings` clean; **42 tests pass, 0 fail** |

### Implemented but not yet tested (runs only on GitHub after push or merge)
| Component | Why untested here |
|---|---|
| PostGIS migration + `test.sql` constraint tests | No PostgreSQL locally; the CI `migrations` job runs up → tests → down → up |
| Workflows: `validation`, `prompt-intake`, `agent-execution`, `agent-review`, `security-audit`, `maintenance` | YAML parses; behavior needs GitHub. Issue- and schedule-triggered workflows run only from the default branch, so they activate after merge |
| `claude-code` provider command line | Flags follow Claude Code CLI documentation; first real run needs the secret |

### Partially implemented
- Ohio directory: 88 counties inventoried, 0 assessed; MARCS-IP seed record unverified, with no sites or talkgroups.
- UI/UX: dense SSR pages with design tokens, dark mode, skip link and semantic tables. React/MapLibre app, audio player and visual regression tests are not started.
- Engineering dashboard: data sources exist (status labels, daily report issue, run logs). No UI or API.

### Planned
DB loader and API on PostgreSQL; auth/RBAC/admin; contributions and moderation; node agent and live feeds;
call archive; Search Console, Bing and IndexNow integrations; webhooks; Discoverability Center; self-improvement
loop; release-management workflow; TypeScript/Python SDKs.

### Blocked by external configuration
| Blocker | Unblocks | Owner |
|---|---|---|
| `ANTHROPIC_API_KEY` Actions secret | Agent execution and independent AI review | Repo admin |
| `OAES_GH_TOKEN` (optional) | CI on agent-opened PRs; agent pushes touching workflows | Repo admin |
| Branch protection with required checks `rust`, `migrations`, `approval-policy` and a required review | Merge policy enforcement | Repo admin |
| Production domain + Search Console/Bing verification | Indexation monitoring, IndexNow | Maintainer |
| FCC ULS file layout verification (fcc.gov blocks automated fetch) | FCC connector | Maintainer, manual |

### Requires human approval
- Merging this PR. It changes protected paths (`.github/workflows/**`, `.openradio/**`, `LICENSES/**`,
  `licensing/**`, `AGENTS.md`), so `approval-policy` fails until a maintainer applies `oaes:human-approved`.
- The data license (proposed ODbL in `LICENSES/DATA.md`) and the contributor terms draft.
- `PRIVACY.md`, `TERMS.md` and `AUDIO-POLICY.md` were not modified; they still need legal review before any live audio.

## 3. Security and licensing considerations
- Untrusted issue text never reaches a shell: workflows pass it through files and environment variables, and classification is deterministic Rust.
- Agent execution needs `oaes:approved` from a user with write permission (checked by API, not just the label).
- Agents get no push or `gh` tools. OAES commits; the workflow pushes; humans merge. Secrets are removed from the environment of gate commands.
- No RadioReference or Broadcastify data or audio is used. Both are enforced as rejected sources in code and in the registry.
- All 58 Rust dependencies use permissive licenses compatible with AGPL-3.0 (THIRD_PARTY_NOTICES.md).

## 4. Next executable milestone
1. Merge this PR after review, then configure the secrets and branch protection above.
2. Open an Engineering prompt issue to exercise intake → approval → agent run end to end.
3. Implement the PostgreSQL loader (ADR-0002) and the first county assessments from cited Ohio DAS documents.
