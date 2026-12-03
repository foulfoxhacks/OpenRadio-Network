# ADR-0001: Rust workspace, modular monolith
Status: accepted (2026-12-03)

Context: the blueprint asks for Rust services without premature microservices.
Decision: one Cargo workspace with library crates per domain (`radio-schema`, `sdrtrunk`, `source-registry`) and one
deployable API binary. Split only when scale or ownership requires it.
Consequences: one build and test command; shared types; easy self-hosting.
