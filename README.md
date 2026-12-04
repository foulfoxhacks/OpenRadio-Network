# 📡 OpenRadio-Network a free community alternative to Radio Reference offering zero paywall and better features:

### The Open Platform for Radio Discovery, Live Listening & Community-Powered Intelligence

**A free, open-source, community-powered alternative to commercial radio directory and scanner-listening platforms.**

[![Open Source](https://img.shields.io/badge/Open%20Source-community%20driven-2ea44f?style=for-the-badge)](#-open-source--governance)
[![API](https://img.shields.io/badge/API-open%20access-2563eb?style=for-the-badge)](#-open-api--developer-ecosystem)
[![Global](https://img.shields.io/badge/Coverage-global%20by%20design-7c3aed?style=for-the-badge)](#-global-coverage-strategy)
[![Community](https://img.shields.io/badge/Built%20with-the%20community-f97316?style=for-the-badge)](#-community--contribution)

[Explore the vision](#-the-vision) · [Features](#-platform-capabilities) · [Architecture](#-technical-architecture) · [Roadmap](#-roadmap) · [Contribute](#-community--contribution) · [API](#-open-api--developer-ecosystem)

---

[Open the directory](https://openradio.foulfoxhacks.dev/) · [Implementation status](ROADMAP.md)

OpenRadio brings radio system directories, live community feeds, receiver infrastructure, geographic exploration, scanner programming, public APIs, and collaborative data stewardship together in one extensible ecosystem.

</div>

> [!IMPORTANT]
> **Project status:** This repository describes the proposed product vision and engineering blueprint. Features, integrations, coverage, and compatibility are not considered implemented until working code, tests, documentation, and operational evidence are published. No partnership, third-party license, or feed authorization is implied.

---

## 🚦 Implementation status

OpenRadio is early. **Working and tested:** the policy-filtered read-only API, server-rendered directory pages (Ohio pilot, 88 counties inventoried and none assessed yet), SDRTrunk v4 playlist tools, the source-licensing policy engine, the PostGIS schema, the SEO/AEO/GEO audit, and the OAES engineering automation. Everything else below is the plan. See [ROADMAP.md](ROADMAP.md) and [engineering/REPORTS/OAES_IMPLEMENTATION_REPORT.md](engineering/REPORTS/OAES_IMPLEMENTATION_REPORT.md).

```
cargo test --workspace          # all tests
cargo run -p openradio-api      # http://127.0.0.1:8080
```

## 🌐 The vision

Radio information and listening are fragmented across directories, streaming services, scanner-programming tools, government records, and independent communities. Important functionality can be separated by subscriptions, proprietary interfaces, incompatible data formats, and limited developer access.

**OpenRadio aims to make the core experience open.**

We are building a platform where anyone can discover publicly documented radio systems, explore frequencies and talkgroups, listen to independently contributed and authorized feeds, create receiver configurations, use a documented API, and improve the underlying information with the community.

OpenRadio is inspired by the breadth of services offered by platforms such as Broadcastify and RadioReference, while pursuing a broader, more interoperable, transparent, and community-owned approach.

### Our commitments

- **Free core access:** No mandatory paid subscription to search public reference data, use ordinary public API endpoints, or access eligible community feeds.
- **Open-source software:** The platform, tools, receiver agent, API clients, and deployment infrastructure are developed in the open.
- **Open API:** Public data access is documented, versioned, and available without a subscription paywall. Fair-use safeguards protect reliability, not exclusivity.
- **Community stewardship:** Contributors can submit, correct, verify, and maintain information with transparent provenance.
- **Provider control:** Receiver and feed operators control what they publish, when they publish it, and when they withdraw it.
- **Global by design:** Countries, regions, licensing regimes, radio protocols, languages, and geographic hierarchies are modeled from the beginning.
- **Responsible operation:** Data rights, privacy, encryption, rebroadcast permissions, retention, and local regulations are part of the architecture.

## ✨ Platform capabilities

> The following is the intended product scope. Roadmap status is not a claim that a feature is already available.

### 📻 OpenRadio Live — Community radio listening

A modern, accessible live listening experience built around independently operated and authorized community feeds.

- Search and browse feeds by country, region, state, province, county, city, category, system, and provider.
- Responsive web player with accessible controls and clear connection state.
- Feed descriptions, schedules, tags, language, time zone, and provider information.
- Favorites, listening history, personal collections, and shareable links.
- Feed health, availability, latency, and last-seen status.
- Provider-submitted status notices and maintenance windows.
- Multiple stream formats and adaptive delivery where supported.
- Optional public feed API and embeddable player for eligible feeds.
- Provider dashboard for feed configuration, metadata, health, and audience analytics.
- Community feed discovery and submission workflow.
- Clear indicators for delayed, offline, restricted, or unavailable feeds.
- Accessibility support, keyboard navigation, and low-bandwidth presentation.

**Future differentiators:** synchronized feed schedules, user-defined listening workspaces, multi-feed monitoring layouts, provider-defined public metadata, and transparent feed reliability history.

### 🗂️ OpenRadio Directory — Global radio reference

A searchable, provenance-aware directory of publicly documented radio communications information.

- Countries, administrative regions, states, provinces, counties, municipalities, and local areas.
- Radio systems and system relationships.
- Sites, transmitters, control-channel records, and documented frequencies.
- Talkgroups, channels, aliases, and agency associations.
- Protocol and system-type classifications.
- Publicly documented conventional and trunked systems.
- Agency, department, service, and operational category indexes.
- Frequency, talkgroup ID, callsign, license, system, and geographic search.
- Record history, source references, verification status, and confidence indicators.
- Duplicate detection and conflicting-record review.
- User corrections, suggested edits, and moderated submissions.
- Data exports with licensing and attribution metadata.

**Future differentiators:** side-by-side record comparisons, source confidence explanations, historical change timelines, machine-assisted duplicate suggestions, and user-defined saved searches.

### 🗺️ OpenRadio Atlas — Geographic exploration

- Interactive map of documented systems, sites, and community receivers.
- Layer controls for systems, sites, frequencies, agencies, and eligible feeds.
- Search by map area, radius, administrative region, or coordinates.
- Site detail panels with source and verification history.
- Receiver coverage observations and provider-defined service areas.
- Clearly distinguished documented facts, estimates, and community observations.
- Map clustering, accessible list alternatives, and downloadable geographic data.
- Privacy-preserving receiver location precision.
- International boundary and administrative-area support.

**Future differentiators:** compare documented site density by region, overlay public terrain/elevation datasets, user-submitted reception reports, and time-aware infrastructure change maps. Do not present modeled coverage as guaranteed reception or publish sensitive infrastructure details without review.

### 🧰 OpenRadio Studio — Scanner and receiver tools

- SDRTrunk playlist generation and validation.
- Select systems, sites, and talkgroups by region or custom collection.
- Generate aliases using consistent naming templates.
- Import user-authorized CSV and supported configuration files.
- Export documented, tested formats.
- Detect duplicate records, missing associations, invalid frequencies, and stale references.
- Save, version, compare, and share user-created configurations.
- Compatibility profiles for supported SDRTrunk releases.
- Configuration linting and actionable diagnostics.
- Portable receiver profiles and backup/restore.
- Future adapters for additional scanner programming and SDR applications, subject to their formats and licenses.

**Design rule:** Never invent an import format. Implement against documented formats and test against real supported application versions.

### 📡 OpenRadio Nodes — Community receiver network

A self-hostable, provider-controlled receiver agent and management service.

- Register and manage user-operated receiver nodes.
- Report node health, software version, hardware capabilities, and configured systems.
- Provider-controlled feed publication and channel eligibility.
- Remote configuration only with explicit operator authorization.
- Pause, disable, or remove a feed or node.
- Secure node identity, scoped credentials, and revocation.
- Local buffering and configurable retention.
- Resource, network, and stream-health metrics.
- Update channels, signed releases, and rollback strategy.
- Multiple nodes and feeds per provider.
- Clear separation between private receiver telemetry and public feed metadata.

**Future differentiators:** provider-defined uptime goals, node capability discovery, federated deployments, community coverage contributions, and privacy-preserving network health maps.

### 🎧 OpenRadio Calls — Authorized call archives

A searchable call-level archive for recordings that a feed or receiver operator is authorized to capture and publish.

- Call metadata and system/talkgroup association.
- Capture time, duration, source node, and publication status.
- Search, filters, and retention policies.
- Authorized audio playback and downloads.
- Provider-defined archive permissions.
- Takedown, correction, and retention controls.
- Provenance and publication audit history.
- Clear distinction between live feeds and archived recordings.

No unauthorized copying of third-party archives. No decryption or circumvention of protected communications. Archive publication must be explicitly enabled by an authorized provider and reviewed against applicable law and platform policy.

### 👥 OpenRadio Community — Collaborative stewardship

- Accounts, profiles, contributor history, and preferences.
- Submission queues and review assignments.
- County, regional, and system maintainers.
- Source-backed corrections and evidence attachments.
- Revision history and transparent moderation actions.
- Discussions attached to records, with abuse controls.
- Contributor reputation based on verified quality, not volume.
- Community guidelines, appeals, and conflict resolution.
- Organization and project workspaces.
- Localization and translation contributions.

### 📊 OpenRadio Insights — Operational transparency

- Public service health and incident history.
- API uptime and latency reporting.
- Feed availability history where providers permit it.
- Data freshness and verification coverage.
- Source ingestion health.
- Public roadmap and release notes.
- Aggregate, privacy-respecting usage analytics.
- Contributor activity and moderation transparency.
- Geographic coverage completeness, clearly distinguished from radio reception coverage.

## 🧭 What should be better than existing platforms?

OpenRadio should not stop at reproducing familiar features. These are proposed improvements to investigate, design, and validate against real user needs.

| Opportunity | OpenRadio approach |
|---|---|
| API access tied to subscriptions | Public, documented API for eligible OpenRadio data |
| Fragmented reference and listening experiences | One account and consistent navigation across directory, maps, tools, and feeds |
| Unclear data freshness | Visible source, last-verified date, confidence, and revision history |
| Difficult data corrections | Structured submissions, evidence, review queues, and transparent decisions |
| Limited portability | Documented exports, user-owned configurations, and self-hosting |
| Static system pages | Interactive maps, record relationships, history, and saved searches |
| Opaque feed reliability | Provider-controlled health metrics and status history |
| Inconsistent scanner configuration workflows | Validated playlist generation from the same canonical dataset |
| Limited contributor recognition | Verifiable contribution history and maintainer roles |
| Unclear licensing | Per-record provenance and rights metadata |
| Geographic silos | Country-neutral administrative hierarchy and localization |
| Weak developer onboarding | SDKs, examples, OpenAPI, changelogs, and a public status page |
| Accessibility gaps | Keyboard-first workflows, semantic UI, contrast, and accessible alternatives to maps |
| No unified personal workspace | Favorites, collections, alerts, saved filters, and configuration profiles |
| Difficult self-hosting | Reproducible Docker deployments, backups, migrations, and operator documentation |

These are product hypotheses, not assertions that every competing service lacks every listed feature. Validate each opportunity through research, user interviews, and comparative testing.

## 🌍 Global coverage strategy

OpenRadio is not an Ohio-only project. Ohio is a practical initial dataset for testing the end-to-end workflow.

The data model must support:

- Country-specific administrative hierarchies.
- Multiple languages and localized agency names.
- Local time zones and date formats.
- Country-specific frequency and licensing conventions.
- Conventional, trunked, and other documented radio system types.
- Region-specific legal and rebroadcast restrictions.
- International source provenance and licensing.
- Multiple geographic coordinate systems where required.

### Initial rollout

1. **Foundation:** Build country-neutral schemas and source provenance.
2. **Ohio pilot:** Validate all 88 counties as an initial regional dataset.
3. **United States expansion:** Add states and territories through repeatable ingestion and review.
4. **International readiness:** Add country-specific adapters, translations, and policy profiles.
5. **Federation:** Allow independently operated OpenRadio instances to share eligible, openly licensed records.

No region should be marked complete without a documented coverage assessment.

## 🔌 Open API & developer ecosystem

The OpenRadio API is a core public product, not a premium upsell.

### Principles

- No mandatory subscription to access eligible public reference endpoints.
- Public OpenAPI specification and changelog.
- Stable, versioned routes and documented deprecation policy.
- Pagination, filters, search, and predictable error responses.
- Attribution and license metadata returned with records.
- Fair-use rate limits, caching guidance, and published service limits.
- Optional keys for identifying applications and managing higher-volume access—not for unlocking ordinary public data.
- No API endpoint may expose restricted third-party data or private receiver telemetry.

### Illustrative endpoints

```http
GET /api/v1/countries
GET /api/v1/regions?country=US
GET /api/v1/regions/US-OH/children
GET /api/v1/systems?country=US&region=US-OH
GET /api/v1/systems/{system_id}
GET /api/v1/systems/{system_id}/sites
GET /api/v1/systems/{system_id}/talkgroups
GET /api/v1/sites?near=39.7589,-84.1916
GET /api/v1/frequencies?region=US-OH
GET /api/v1/talkgroups?system={system_id}
GET /api/v1/agencies?region=US-OH
GET /api/v1/feeds?region=US-OH
GET /api/v1/feeds/{feed_id}/status
GET /api/v1/sources/{source_id}
GET /api/v1/exports/sdrtrunk?region=US-OH
```

These routes are proposed examples. Final schemas and route behavior must be defined in the OpenAPI specification.

### Developer deliverables

- OpenAPI 3.x specification.
- TypeScript client.
- Rust client.
- Python client.
- Example applications.
- Webhook documentation.
- Public API status page.
- Sandbox dataset.
- Integration tests and SDK compatibility matrix.

## 🧱 Technical architecture

Build a modular platform with clear domain boundaries. Start as a well-structured modular application; split services when scaling or ownership boundaries justify it.

| Layer | Proposed technology | Responsibility |
|---|---|---|
| Web | TypeScript, React, SSR framework | Public site, directory, player, dashboard |
| API | Rust services | Search, records, auth, contributions, integrations |
| Database | PostgreSQL + PostGIS | Canonical records and geographic queries |
| Cache / jobs | Redis or equivalent | Caching, queues, transient state |
| Search | PostgreSQL initially; dedicated search engine when justified | Full-text and faceted search |
| Streaming | Provider-authorized ingest and gateway | Live audio delivery |
| Object storage | S3-compatible storage | Authorized archives, attachments, backups |
| Node agent | Rust where practical | Receiver health and provider-controlled publishing |
| Observability | OpenTelemetry-compatible stack | Logs, metrics, traces |
| Deployment | Docker, CI/CD | Reproducible self-hosted and hosted environments |

### Architecture boundaries

1. **Reference data:** source-aware records, licensing, revisions, and verification.
2. **Feed services:** feed ownership, authorization, metadata, health, and delivery.
3. **Receiver network:** node identity, private telemetry, operator controls, and updates.
4. **Archive services:** authorized recordings, retention, access, and takedowns.
5. **Developer platform:** public API, SDKs, keys, quotas, and webhooks.
6. **Community operations:** submissions, moderation, maintainers, and audit history.

Do not couple audio availability to reference database availability. A feed outage must not take down directory search; a data ingestion failure must not silently alter live feed configuration.

## 🗃️ Data model and provenance

Core entities should include:

- `Country`
- `AdministrativeRegion`
- `Municipality`
- `Agency`
- `RadioSystem`
- `RadioSite`
- `FrequencyAssignment`
- `Talkgroup`
- `Channel`
- `Protocol`
- `LicenseRecord`
- `Source`
- `SourceLicense`
- `SourceSnapshot`
- `ProvenanceRecord`
- `VerificationEvent`
- `Contribution`
- `ModerationAction`
- `ReceiverNode`
- `Feed`
- `FeedAuthorization`
- `FeedStatusEvent`
- `CallRecord`
- `ArchiveAsset`
- `Playlist`
- `PlaylistItem`
- `User`
- `Organization`
- `Favorite`
- `Collection`
- `AuditEvent`

Every imported or contributed record should retain:

- Source identity and source record identifier.
- Acquisition method and timestamp.
- Applicable license and permitted uses.
- Contributor or importing organization.
- Verification state and reviewer.
- Confidence and conflict state.
- Revision history.
- Geographic scope.
- Public/private/restricted visibility.

**Never assume that information visible on a website is automatically free to republish.** Facts, compilations, database rights, contractual restrictions, trademarks, and recordings can have different legal treatment. Have qualified counsel review source-specific policies and the intended use before enabling an ingestion connector.

## 🧾 Source registry and ingestion policy

Every source connector must declare:

- Source owner and official documentation.
- Authorization basis.
- Approved access method.
- Fields permitted for ingestion.
- Storage and retention limits.
- Redistribution and derivative-work permissions.
- Attribution requirements.
- Rate limits and refresh intervals.
- Geographic and content restrictions.
- Last legal/policy review.
- Disable and deletion procedures.

### Source classes

**Class A — Openly reusable sources:** Official or independently published records whose license or legal status permits the intended use.

**Class B — Licensed sources:** Data obtained through a written license or approved API terms. Enforce the granted scope and do not assume redistribution is permitted.

**Class C — Community contributions:** Independently supplied data with explicit contributor terms, evidence, moderation, and provenance.

**Class D — User-private imports:** Personal files and configurations that remain private unless the user explicitly contributes eligible content under the contribution terms.

### Competitive research policy

Broadcastify and RadioReference may be researched for product capabilities, user workflows, public documentation, and permitted integration opportunities. Their interfaces, terms, APIs, and data licensing must be reviewed before any connector is enabled.

Do not build unauthorized scraping, credential sharing, paywall circumvention, CAPTCHA bypass, proxy evasion, or bulk copying of restricted databases or audio. If permission is unavailable, reproduce the *functionality* using independent sources and community-created data—not copied proprietary content.

## 🔐 Safety, privacy, and legal operations

OpenRadio must not facilitate decryption or circumvention of protected communications.

Before any feed is published, require a documented eligibility review covering the provider's authority, applicable law, system restrictions, content sensitivity, and rebroadcast permissions.

Controls include:

- Encryption and restricted-channel exclusion.
- Feed-level publication allowlists.
- Provider pause and revocation.
- Configurable archive retention.
- Takedown and appeal workflow.
- Abuse reporting and moderation.
- Private receiver telemetry by default.
- Coarse or hidden receiver location.
- Least-privilege credentials.
- Signed agent updates and revocation.
- Audit trails for administrative actions.
- Security contact and vulnerability disclosure policy.

Obtain jurisdiction-specific legal review for live public-safety audio, recording, retention, and redistribution before launching those features.

## 🧑‍🤝‍🧑 Open source & governance

OpenRadio should be independently deployable and community-auditable.

Proposed governance:

- Public roadmap and architecture decisions.
- Transparent issue and pull-request process.
- Maintainer responsibilities and succession planning.
- Published security and moderation policies.
- Contributor license terms that clearly explain rights granted.
- Third-party data licenses kept separate from software licensing.
- Documented release and versioning policy.
- Self-hosting guide and reproducible deployment.
- Community feedback and appeal channels.

### Licensing strategy

Choose licenses per artifact rather than applying one license indiscriminately:

- **Application code:** A permissive or copyleft open-source license, selected after governance review.
- **Schemas and documentation:** An appropriate open license.
- **Community datasets:** A data license that supports the intended reuse while preserving attribution and source restrictions.
- **Third-party records:** Retain their original license and permitted-use limitations.
- **Audio:** Provider-defined, explicit publication and archive permissions.

A public API does not make every record it can technically retrieve freely redistributable. Enforce rights at record and field level.

## 🧪 Quality, reliability & operations

Required automated checks:

- Schema and migration tests.
- Source permission and license-policy tests.
- Duplicate and conflict detection.
- Frequency and identifier validation.
- Geographic hierarchy validation.
- API contract and regression tests.
- Playlist import/export compatibility tests.
- Receiver authentication and revocation tests.
- Feed authorization and takedown tests.
- Archive retention tests.
- Accessibility and responsive UI checks.
- Security scanning and dependency review.
- Backup restoration exercises.
- Load tests for search, API, and streaming independently.

Publish operational dashboards for API availability, ingestion freshness, feed status, and incidents. Do not publish private provider telemetry.

## 🗺️ Repository blueprint

```text
OpenRadio/
├── apps/
│   ├── web/                    # Public directory, live player, maps
│   ├── admin/                  # Moderation and operations
│   ├── mobile/                 # Optional mobile client
│   ├── node-manager/           # Receiver provider dashboard
│   └── docs/                   # Developer and operator documentation
├── services/
│   ├── api/                    # Public and authenticated APIs
│   ├── identity/               # Accounts and permissions
│   ├── directory/              # Radio reference domain
│   ├── source-registry/         # Source and license policies
│   ├── ingestion/               # Authorized source connectors
│   ├── verification/            # Review and provenance
│   ├── community/               # Contributions and moderation
│   ├── feed-manager/            # Feed ownership and metadata
│   ├── stream-gateway/          # Authorized audio delivery
│   ├── archive/                 # Authorized call archives
│   ├── node-control/            # Receiver registration and health
│   ├── playlist-generator/      # SDRTrunk and other exports
│   └── notifications/           # Alerts and webhooks
├── agents/
│   └── openradio-node/          # Self-hostable receiver agent
├── packages/
│   ├── radio-schema/
│   ├── api-client-typescript/
│   ├── api-client-rust/
│   ├── api-client-python/
│   ├── sdrtrunk/
│   ├── ui/
│   └── shared-config/
├── data/
│   ├── seed/
│   ├── schemas/
│   └── examples/
├── infrastructure/
│   ├── docker/
│   ├── deployment/
│   ├── observability/
│   ├── storage/
│   └── backups/
├── documentation/
│   ├── architecture/
│   ├── api/
│   ├── data-governance/
│   ├── operations/
│   ├── security/
│   ├── contributors/
│   └── decisions/
├── licensing/
│   ├── software/
│   ├── datasets/
│   ├── source-register/
│   └── contributor-terms/
├── tests/
│   ├── integration/
│   ├── contract/
│   ├── security/
│   ├── compatibility/
│   └── fixtures/
├── .github/
│   ├── ISSUE_TEMPLATE/
│   ├── workflows/
│   └── PULL_REQUEST_TEMPLATE.md
├── CONTRIBUTING.md
├── CODE_OF_CONDUCT.md
├── SECURITY.md
├── GOVERNANCE.md
├── LICENSE
└── README.md
```

This is a target structure. Create directories when their corresponding implementation is scheduled; do not populate the repository with empty scaffolding and claim the services exist.

## 🚀 Roadmap

### Phase 0 — Product and legal foundation
- [ ] Competitive feature and UX research.
- [ ] Source inventory and licensing matrix.
- [ ] Governance and contribution model.
- [ ] Data schema and provenance design.
- [ ] Architecture decision records.
- [ ] Security and privacy threat model.

### Phase 1 — OpenRadio Core
- [ ] Repository and CI foundation.
- [ ] Country-neutral geographic model.
- [ ] Radio system, site, frequency, and talkgroup schema.
- [ ] Source registry and license enforcement.
- [ ] Public API and OpenAPI documentation.
- [ ] Admin and moderation foundation.
- [ ] Searchable directory MVP.

### Phase 2 — Global directory pilot
- [ ] Ohio 88-county assessment dataset.
- [ ] Independent US state data pipeline.
- [ ] Source-backed system and site pages.
- [ ] Talkgroup and frequency explorer.
- [ ] Interactive Atlas.
- [ ] CSV and documented export formats.
- [ ] Data freshness and verification reporting.

### Phase 3 — OpenRadio Studio
- [ ] SDRTrunk format research and fixtures.
- [ ] Playlist generation.
- [ ] Import and validation.
- [ ] Region and custom collection builder.
- [ ] Alias templates.
- [ ] Versioned saved configurations.

### Phase 4 — OpenRadio Live
- [ ] Provider onboarding.
- [ ] Feed authorization workflow.
- [ ] Browser player.
- [ ] Feed directory and health checks.
- [ ] Provider dashboard.
- [ ] Stream gateway and operational monitoring.

### Phase 5 — OpenRadio Nodes and Calls
- [ ] Self-hostable receiver agent.
- [ ] Secure node identity and revocation.
- [ ] Provider-controlled publishing.
- [ ] Authorized call ingestion.
- [ ] Archive retention and takedown.
- [ ] Multi-node provider support.

### Phase 6 — Community and ecosystem
- [ ] Contributor profiles.
- [ ] Moderated data submissions.
- [ ] Regional maintainers.
- [ ] Webhooks and SDKs.
- [ ] Community integrations.
- [ ] Federation between independently operated instances.

### Phase 7 — Scale and internationalization
- [ ] Additional countries and administrative hierarchies.
- [ ] Localization.
- [ ] Country-specific policy profiles.
- [ ] Regional infrastructure and caching.
- [ ] International source partnerships.
- [ ] Federated discovery.

## 📈 Success metrics

Measure actual utility and reliability, not vanity metrics alone.

- Number of verified systems, sites, and talkgroups.
- Percentage of records with traceable provenance.
- Data freshness by source and region.
- Number of active community contributors.
- Correction acceptance and review time.
- Public API uptime and latency.
- Number of independently operated receiver nodes.
- Number of authorized, active feeds.
- Feed availability and provider retention.
- Successful playlist exports and compatibility tests.
- Accessibility and search performance.
- Successful backup restoration and incident recovery.

Do not claim global coverage, complete datasets, or production readiness without evidence.

## 🤝 Community & contribution

We welcome developers, radio enthusiasts, researchers, receiver operators, documentation writers, designers, translators, and data maintainers.

Ways to contribute:

- Improve the codebase.
- Build and test source connectors.
- Submit independently sourced radio records.
- Verify existing records.
- Operate an authorized community feed.
- Test SDRTrunk exports.
- Improve maps and accessibility.
- Write documentation.
- Review security and licensing controls.
- Help localize the platform.

Before contributing data, review its source rights and the project's contribution terms. Never upload private, restricted, or third-party material without permission.

## 🛡️ Responsible use

OpenRadio is intended for lawful radio-system research, public information, education, and authorized community listening.

The project does not support decrypting protected communications, bypassing access controls, evading source restrictions, or publishing feeds without appropriate authority and permissions. Contributors and operators are responsible for complying with applicable laws and platform policies.

Report security vulnerabilities privately using the process in [SECURITY.md](SECURITY.md). Report content, privacy, or rights concerns through the documented moderation and takedown process.

## 📚 Documentation

Documentation will be maintained alongside implementation:

- [Architecture](documentation/architecture/)
- [API](documentation/api/)
- [Data governance](documentation/data-governance/)
- [Operations](documentation/operations/)
- [Security](documentation/security/)
- [Contributor guide](documentation/contributors/)
- [Architecture decisions](documentation/decisions/)

Links become active as the corresponding documents are added.

## 💬 Join the project

**OpenRadio is built in the open, for the community.**

If you believe public radio reference information and developer tooling should be accessible, interoperable, and community-maintained, help us build it.

- Open an issue with a clear problem statement.
- Propose features with use cases and acceptance criteria.
- Submit small, reviewable pull requests.
- Include tests and documentation.
- Preserve source provenance and licensing information.

---

<div align="center">

### 📡 OpenRadio

**The community should be able to explore, understand, and build on radio information—without a subscription gate around the core platform.**

*Discover freely. Contribute responsibly. Build openly.*

</div>
