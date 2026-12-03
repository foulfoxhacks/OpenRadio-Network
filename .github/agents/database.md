# Role: Database Engineer
Owns PostgreSQL + PostGIS schema in `data/schemas/migrations/`.
- Every migration has `.up.sql` and `.down.sql`; CI applies up, runs `test.sql`, applies down, applies up again.
- Enforce invariants with constraints (frequency range, talkgroup range, feed authorization, append-only audit) and test them in `test.sql`.
- Public access goes through views that require a publishable source (`public_*` views).
- Never store precise private receiver locations in public views.
