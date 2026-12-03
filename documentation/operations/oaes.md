# Operating OAES

## Flow
1. Someone opens an **Engineering prompt** issue (label `oaes`) → `prompt-intake` classifies it, posts the specification
   with the embedded task record, and applies `oaes:status/specified`, `oaes:class/*` and `area:*` labels.
2. A maintainer reviews the spec and applies **`oaes:approved`** → `agent-execution` checks the labeller's permission,
   runs `oaes run` (agent → gates → up to 3 repairs), pushes `oaes/<id>-<slug>`, and opens a PR (a draft PR if blocked).
3. `agent-review` posts an independent read-only AI review. `validation` runs all gates. `approval-policy` fails until a
   maintainer applies **`oaes:human-approved`** when protected paths changed.
4. A human approves and merges. `maintenance` updates the "OAES status report" issue daily.

## Administrator setup (not done automatically)
| Item | Where | Why |
|---|---|---|
| Provider credentials: **either** the `ANTHROPIC_API_KEY` secret **or** workload identity federation | Secret: Settings → Secrets → Actions. Federation: repository *variables* `ANTHROPIC_FEDERATION_RULE_ID`, `ANTHROPIC_ORGANIZATION_ID` (plus `ANTHROPIC_SERVICE_ACCOUNT_ID`, and `ANTHROPIC_WORKSPACE_ID` when the rule covers several workspaces) | Default `claude-code` provider. With neither, tasks block with a clear message. Federation stores no key: the job trades its GitHub OIDC token (audience `https://api.anthropic.com`) for a short-lived token. The `agent-review` workflow still uses only the API key |
| `OAES_GH_TOKEN` secret (optional) | Fine-grained token or GitHub App: contents + pull-requests + issues write | PRs opened with the default token do not trigger CI |
| Branch protection on `main` | Settings → Branches | Require PR review; require `rust`, `migrations` and `approval-policy` checks; block force-push |
| Who may apply `oaes:approved` / `oaes:human-approved` | Collaborator roles | Labels need triage+; execution additionally requires write |
| Private vulnerability reporting, secret scanning, Dependabot alerts | Settings → Code security | Referenced by `SECURITY.md` |

## Reliability
- **Provider fallback.** `fallback_providers` in `.openradio/config.json` lists providers to try, in order, when the
  chosen one has no credentials, cannot start, or reports an authentication, permission, credit, rate-limit or
  capacity error. These outages never use a repair attempt. Add a second provider there for provider independence.
- **Outage handling.** If every provider is unavailable, the task becomes `blocked` with the reason. The run log
  is still committed to the task branch.
- **State survives sessions.** After every run, even a failed one, the workflow posts an `OAES state` comment with
  the updated task record. Recovery reads only comments from `github-actions[bot]`, so a task block pasted by anyone
  else is ignored.
- **Resume.** Re-applying `oaes:approved` restarts from the task branch. Its commits and the earlier run logs are
  kept, and the agent is told to continue rather than redo work. A `blocked` task gets a fresh repair budget on
  re-approval. A task left `executing` or `verifying` by a killed session is recorded as interrupted, then resumed.
  An existing PR for the branch gets a comment instead of a duplicate PR.

## Local use
```
cargo run -p oaes -- intake --title "Add county assessment for Greene" --prompt-file prompt.md --out-task task.json
cargo run -p oaes -- prompt --task task.json
cargo run -p oaes -- run --task task.json --provider claude-code --base main   # add --no-fallback to pin one provider
cargo run -p oaes -- state-comment --task task.json
cargo run -p oaes -- gates --files changed.txt
```
Use the `custom` provider for any other agent CLI that reads the prompt on stdin.

## Limits
`max_parallel_agents` is advisory. GitHub concurrency groups serialize runs per issue, not globally.
Workflow-file changes made by an agent cannot be pushed with the default token (GitHub forbids it); use `OAES_GH_TOKEN` with
`workflows` permission, or have a human make those changes.
