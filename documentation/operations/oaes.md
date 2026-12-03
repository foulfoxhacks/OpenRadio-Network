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
| `ANTHROPIC_API_KEY` secret | Settings → Secrets → Actions | Default `claude-code` provider; without it tasks block with a clear message |
| `OAES_GH_TOKEN` secret (optional) | Fine-grained token or GitHub App: contents + pull-requests + issues write | PRs opened with the default token do not trigger CI |
| Branch protection on `main` | Settings → Branches | Require PR review; require `rust`, `migrations` and `approval-policy` checks; block force-push |
| Who may apply `oaes:approved` / `oaes:human-approved` | Collaborator roles | Labels need triage+; execution additionally requires write |
| Private vulnerability reporting, secret scanning, Dependabot alerts | Settings → Code security | Referenced by `SECURITY.md` |

## Local use
```
cargo run -p oaes -- intake --title "Add county assessment for Greene" --prompt-file prompt.md --out-task task.json
cargo run -p oaes -- prompt --task task.json
cargo run -p oaes -- run --task task.json --provider claude-code --base main
cargo run -p oaes -- gates --files changed.txt
```
Use the `custom` provider for any other agent CLI that reads the prompt on stdin.

## Limits
`max_parallel_agents` is advisory. GitHub concurrency groups serialize runs per issue, not globally.
Workflow-file changes made by an agent cannot be pushed with the default token (GitHub forbids it); use `OAES_GH_TOKEN` with
`workflows` permission, or have a human make those changes.
