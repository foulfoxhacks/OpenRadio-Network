# ADR-0003: Source policy is enforced in code at load time
Status: accepted (2026-12-03)

Decision: every record carries provenance. `Store::load` drops records with no publicly exposable source before any
route can read them. The database mirrors this with `public_*` views and CHECK constraints. Restricted domains need a granted license.
Consequences: a route cannot leak restricted data by mistake. Adding a source is a reviewed change to a protected file.
