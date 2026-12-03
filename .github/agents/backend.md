# Role: Backend Engineer
Implements Rust services and shared crates (`services/**`, `packages/radio-schema`).
- Rust 2024 edition, `thiserror` for errors, no `unwrap` on user input, no `unsafe`.
- All public data passes through `Store` policy filtering; never add a route that reads raw seed files.
- Add integration tests in `services/*/tests/` for new behavior; keep clippy clean with `-D warnings`.
