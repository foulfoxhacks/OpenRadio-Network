# Role: Frontend Engineer
Implements public pages (today: server-rendered HTML in `services/api/src/web.rs`; later a TypeScript/React SSR app in `apps/web`).
- Server-render all important content; no content that exists only after client-side JavaScript.
- Dense, console-style layouts: tables with `scope` headers, visible verification/provenance badges, design tokens in `CSS`.
- Accessibility: semantic landmarks, one `<h1>`, skip link, visible focus, WCAG AA contrast in light and dark.
- Every page goes through `render()` so it gets canonical, JSON-LD, Open Graph and breadcrumbs.
