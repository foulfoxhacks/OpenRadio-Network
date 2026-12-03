## Summary

Describe what this pull request changes and why.

## Type of change

- [ ] Bug fix
- [ ] Feature
- [ ] Documentation
- [ ] Data/schema change
- [ ] Security/privacy change
- [ ] Build or CI change

## Verification

- [ ] Tests added or updated where appropriate
- [ ] Tests and checks run locally or in CI
- [ ] Documentation updated
- [ ] No secrets or personal data included
- [ ] Data provenance and licensing reviewed, if applicable
- [ ] Security and privacy impact considered

## Related issue

Closes #

## Additional notes

Include migration, compatibility, rollout, or rollback notes.

## OpenRadio checks

- [ ] `cargo fmt`, `cargo clippy -D warnings` and `cargo test --workspace` pass
- [ ] Public-facing change: SEO/AEO/GEO impact assessed and `seo-audit` has zero blocking findings
- [ ] New or changed data has provenance; new sources pass `openradio-policy`
- [ ] Protected paths (see `.openradio/permissions.json`) changed? A maintainer must review and apply `oaes:human-approved`
- [ ] OAES task (if any): handoff report in `engineering/HANDOFFS/`
