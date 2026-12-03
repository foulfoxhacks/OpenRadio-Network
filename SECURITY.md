# Security Policy

## Supported versions

OpenRadio-Network is currently in early development. Security fixes are
prioritized for the latest development branch. Support for stable releases
will be documented when stable releases exist.

| Version | Support |
| --- | --- |
| `main` | Active development |
| Stable releases | Not yet established |

## Reporting a vulnerability

Please use GitHub's **Private vulnerability reporting** feature if it is
enabled for this repository. Do not publish exploitable vulnerabilities,
credentials, private receiver details, or sensitive personal information in
public issues or discussions.

If private reporting is unavailable, contact the repository maintainers
through a private channel listed in the repository's GitHub profile. Do not
include secrets or sensitive data in a public report.

Please include:
- A concise description and potential impact.
- Affected component, version, or commit.
- Reproduction steps or a safe proof of concept.
- Relevant logs with secrets and personal information removed.
- Suggested mitigation, if known.

## Security-sensitive areas

Reports involving authentication, authorization, API credentials, receiver
enrollment, remote node management, feed publishing, private location data,
audio storage, imports/exports, CI/CD, and release artifacts are especially
important.

## Disclosure

Maintainers will acknowledge reports when reasonably possible, assess impact,
coordinate a fix, and publish an advisory when appropriate. Please allow time
for investigation and remediation before public disclosure.

## Operational expectations

Deployers are responsible for secure configuration, access controls, updates,
backups, monitoring, and compliance with applicable law. No software release
should be assumed secure merely because it is published in this repository.

## GitHub setup required

Enable private vulnerability reporting in repository Settings. Consider
Dependabot alerts, dependency review, secret scanning, push protection, and
code scanning where available. These settings are not enabled by this file.
