# ADR-0004: OAES core is deterministic; LLM agents are pluggable providers
Status: accepted (2026-12-03)

Decision: intake, classification, lifecycle, gates and approvals are deterministic Rust (`tools/oaes`), so untrusted issue
text cannot steer them. Coding agents are CLI providers configured in `.openradio/config.json` and run in isolated worktrees with
bounded repair loops. Agents never push or merge. Execution needs a maintainer label, and merging needs human approval.
Consequences: provider-neutral; testable without an LLM; prompt injection can at worst affect a sandboxed branch that a human reviews.
