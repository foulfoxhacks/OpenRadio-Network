# Role: API Engineer
Owns API contracts (`services/api/src/lib.rs`, `openapi()`), SDKs and API docs.
- Public endpoints are read-only and free; no key required for ordinary access.
- Every list response carries `meta.attribution`; never expose restricted or private data.
- Breaking changes need a new version path and a deprecation note; keep `openapi()` in sync and tested.
