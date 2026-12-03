# OAES and platform foundation — implementation report

Date: 2026-12-03 · Branch: `oaes/foundation` · Author: Claude Code agent session for FoulFoxHacks.

## 0. Update: reliability session (2026-12-03, after PR #1 merged)

**Already implemented.** Everything in sections 1–4 below. PR #1 was merged into `main`, along with Dependabot PRs
#2–#6 (roxmltree 0.21.2; checkout v7, gitleaks-action v3, upload-artifact v7, setup-node v6).

**Independently verified this session** (re-run, not taken from the earlier report):
- `main` CI: `rust` and `migrations` pass on GitHub, against `postgis/postgis:17-3.5`. This is the first real run of the schema and its constraint tests.
- Each Dependabot PR passed `rust`, `migrations`, `rust-advisories`, `secrets` and `approval-policy` before merging.
- Locally on `oaes/reliability`: `cargo fmt --check`, `clippy -D warnings`, and 46 workspace tests pass, 4 of them new. `oaes check` OK.

**Failures found.**
| Failure | Cause | Status |
|---|---|---|
| `dependency-review` failed on every PR | The repository's dependency graph is disabled, so the API returns 403 | Repaired: the job now probes the API first and skips with a warning. Enabling the graph (Settings → Code security) restores the review |
| `anthropic-wif-test` (added by the maintainer) fails | Token exchange returned `authentication_error: Authentication failed`. The federation rule did not accept this run's GitHub OIDC token: issuer, subject (`repo:foulfoxhacks/OpenRadio-Network:ref:refs/heads/main` for pushes) or audience mismatch, or a workspace ID is missing for a multi-workspace rule | Blocked. Needs the rule checked in the Anthropic Console; it cannot be fixed from the repository |
| Task specs could be spoofed | `recover` and intake trusted the last `<!-- oaes-task -->` block in *any* comment, so anyone could inject a task record before a maintainer approved | Repaired: only `github-actions[bot]` comments are read |
| A provider outage used up the repair budget | Auth or capacity failures counted as failed attempts | Repaired: they block immediately, or fall back, without using repairs |
| Sessions could not resume | The task record was never written back, and re-running failed because the task branch already existed | Repaired: state comment after every run, resume from the existing branch, logs appended |

**Configuration missing.** None of these exist yet: the `ANTHROPIC_API_KEY` secret, the federation variables
(`ANTHROPIC_FEDERATION_RULE_ID`, `ANTHROPIC_ORGANIZATION_ID`), `OAES_GH_TOKEN`, branch protection on `main`, and the
dependency graph. Until one form of provider credentials works, agent execution blocks cleanly.

**Repaired or added.** Provider credentials as any-of lists (`ANTHROPIC_API_KEY` or `ANTHROPIC_AUTH_TOKEN`).
Workload identity federation in `agent-execution`, with masked tokens and only the error type/message reported.
A `fallback_providers` chain (`ChainAdapter`) for provider independence. Outage classification. Resume from an
existing branch with appended run logs. Interrupted-state recovery. Fresh repair budget on re-approval. A PR
comment instead of a duplicate PR. `oaes state-comment`. See `documentation/operations/oaes.md` → Reliability.

**Still blocked.** End-to-end prompt → agent → PR needs working provider credentials (above). Intake and the
blocked path can be exercised without them. `agent-review` supports only the API key. No second agent provider
is configured: `fallback_providers` is empty until a maintainer chooses one.

**Next dependency-ready task.** The PostgreSQL/PostGIS loader (ADR-0002): load `data/seed` into the migrated
schema, idempotently, with policy filtering, tested in the `migrations` CI job. It needs no external credentials.

### Outcome (end of session)
- Merged into `main`: #8 (reliability), #9 (seed loader), Dependabot #2–#7. The maintainer removed `anthropic-wif-test`.
  Remote branches are deleted.
- `main` verified locally after merge: 47 tests pass, fmt and clippy clean, SEO audit 0 blockers, `oaes check` OK. On
  GitHub, `validation` passes, including `migrations`, which now loads the seed into PostGIS twice with identical counts.
- **Seed loader done** (`openradio-sql`, ADR-0002 update).
- The `ANTHROPIC_API_KEY` secret now exists (added 18:57 UTC), but the `agent-review` run on #8 exited 1 two seconds
  after starting the CLI, without a message. #10 makes the workflow report the CLI's error. Until that error is known
  and fixed, the prompt → agent → PR test is not run, because agent execution uses the same credential.
- **Next dependency-ready task:** a database-backed `Store` (API on PostgreSQL behind the same interface), then Ohio
  county assessments from cited public sources. Neither needs new credentials.

### Brand identity (2026-12-03)
The site now follows the Open-Radio Network brand sheet: Midnight theme, the six-color palette, an Orbitron
wordmark and headings, Montserrat body, and the tagline. The public name is *Open-Radio Network*. The logo,
favicon, OG card and font files are wired, but each appears only once its file is added under
`services/api/assets/` (see its README). The image files are not in the repository yet.

### End-to-end pipeline test (issue #12, 2026-12-03)
A harmless docs-only task, run on GitHub against the merged `main`.
| Stage | Result |
|---|---|
| Intake (`prompt-intake`) | **Pass.** Spec comment, embedded task `OR-12`, and status/class/area labels |
| Approval gate | **Pass.** `oaes:approved` from a user with admin permission accepted |
| Task recovery (bot comments only) | **Pass** |
| Credentials | **Pass.** `ANTHROPIC_API_KEY` found |
| Agent run | **Blocked by the provider:** `credit balance is too low`. Classified as an outage, so 0 repair attempts were used and the run log was committed |
| Branch push | **Pass** |
| Task state saved to the issue | **Pass.** `OAES state` comment with the blocked record |
| Pull request | **Failed:** *GitHub Actions is not permitted to create or approve pull requests* (repository setting) |
The independent review on #11 failed for the same reason (`Credit balance is too low`), now reported on the PR itself.

Repairs from this test: when a run changes nothing but run logs, the workflow comments instead of opening a PR.
When PR creation fails, it comments with the exact fix. Intake no longer selects agents from a request's
"Out of scope" section, classifies "docs only" requests as documentation (documentation agent only), and drops
the `[Prompt]:` tag from branch names.

To finish the test, the maintainer must: (1) add Anthropic API credits; (2) enable *Allow GitHub Actions to
create and approve pull requests* or add `OAES_GH_TOKEN`; (3) re-apply `oaes:approved` on #12. The task resumes on
branch `oaes/or-12-prompt-oaes-pipeline-test-add-a-short-gl`. Its recorded branch name keeps the old format.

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
| `ANTHROPIC_API_KEY` secret, or a working federation rule plus the `ANTHROPIC_FEDERATION_RULE_ID` / `ANTHROPIC_ORGANIZATION_ID` variables | Agent execution (either); independent AI review (key only) | Repo admin |
| Dependency graph (Settings → Code security) | `dependency-review` on PRs (skipped with a warning until then) | Repo admin |
| `OAES_GH_TOKEN` (optional) | CI on agent-opened PRs; agent pushes touching workflows | Repo admin |
| Branch protection with required checks `rust`, `migrations`, `approval-policy` and a required review | Merge policy enforcement | Repo admin |
| Production domain + Search Console/Bing verification | Indexation monitoring, IndexNow | Maintainer |
| FCC ULS file layout verification (fcc.gov blocks automated fetch) | FCC connector | Maintainer, manual |

### Requires human approval
- (Done: PR #1 merged by the maintainer.) Merging it required approval because it changed protected paths (`.github/workflows/**`, `.openradio/**`, `LICENSES/**`,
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
