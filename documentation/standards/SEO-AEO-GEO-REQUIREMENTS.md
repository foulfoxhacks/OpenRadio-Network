# OpenRadio SEO / AEO / GEO engineering standard

**Status:** mandatory for every public page and every feature that produces public content.
**Enforced by:** `cargo run -p openradio-api --bin seo-audit` (CI job `validation / rust`), the `seo`
quality gate in `.openradio/quality-gates.json`, and the SEO agent (`.github/agents/seo.md`).

Search engines decide what they crawl, index and rank. This standard enforces *technical
readiness and content quality*; it never claims or guarantees indexing or ranking outcomes.

## Disciplines
| Discipline | Objective |
|---|---|
| SEO | Search engines can crawl, understand and index useful pages |
| AEO | Answer engines can extract accurate, sourced answers |
| GEO | Generative systems can discover, understand, attribute and cite OpenRadio |
| Geographic SEO | People find radio information by country, region, county and locality |

## Release-blocking rules (implemented in `services/api/src/audit.rs`)
| Rule id | Requirement | Behavior |
|---|---|---|
| `title` | Every HTML page has a non-empty `<title>` | Block |
| `description` | Meta description ≥ 20 characters | Block |
| `canonical`, `canonical-mismatch` | Canonical present; indexable pages self-canonical | Block |
| `duplicate-title`, `duplicate-canonical` | No two indexable pages share a title or canonical | Block |
| `h1` | Exactly one `<h1>` | Block |
| `lang` | `<html lang>` declared | Block |
| `structured-data` | Every JSON-LD block parses and has `@context` | Block |
| `img-alt` | Every `<img>` has `alt` | Block |
| `broken-link` | Every internal link and sitemap URL returns < 400 | Block |
| `sitemap-missing` | Every indexable page (and every `eligible_urls` entry) is in the sitemap | Block |
| `sitemap-noindex` | No `noindex` page is in the sitemap | Block |
| `sitemap-duplicate`, `sitemap` | Sitemap index and child sitemaps valid, same-origin, no duplicates | Block |
| `robots`, `robots-blocks-indexable` | robots.txt has a Sitemap line and does not block indexable pages | Block |
| `llms-txt` | `/llms.txt` and `/llms-full.txt` are served | Block |
| `attribution` | Sourced record pages (`/systems/*/`) show a Sources section | Block |
| Thin pages | Pages without useful content are `noindex` and excluded from sitemaps (`Store::county_indexable`, `Store::system_indexable`) | Enforced in code |
| Ranking / indexing changes | Observed in Search Console / Bing | Monitor, not block |

## Required infrastructure — status
| Item | Status |
|---|---|
| Server-rendered HTML for all public pages | Implemented (`web.rs`) |
| Unique title + description, canonical, breadcrumbs, `lang` | Implemented, audited |
| JSON-LD `@graph`: Organization (FoulFoxHacks), WebSite, WebPage, BreadcrumbList, plus Country / AdministrativeArea / Dataset / SoftwareApplication / TechArticle per page type | Implemented |
| Open Graph + Twitter card metadata | Implemented (no images yet, so no image alt to manage) |
| Sitemap index split by content type (`pages`, `regions`, `systems`) with `lastmod` | Implemented |
| Branded XSL sitemap presentation (`/sitemap.xsl`) | Implemented |
| robots.txt with deliberate crawler policy | Implemented (all crawlers allowed; playlist downloads excluded) |
| `llms.txt`, `llms-full.txt` (supplementary, generated from the same data) | Implemented |
| Hreflang | Not applicable until translations exist |
| Search Console / Bing / IndexNow / webhooks / Discoverability dashboard | Planned — see `documentation/seo/` |
| Core Web Vitals monitoring, visual regression | Planned (needs a deployed site / the React app) |

## Content rules
- Answer first: each reference page opens with a factual summary built only from stored data
  (what it is, where, operator, how many sites/talkgroups, verification, last updated, feed availability).
- Tables for technical data, with `scope` headers. Sources next to claims. Verification badges on every record.
- Structured data mirrors visible content; unknown facts are omitted, never invented.
- No FAQ schema without real FAQ content. No keyword stuffing, fabricated authority, or mass-generated pages.
- Publisher and author: **FoulFoxHacks**, consistently (HTML meta, JSON-LD Organization, llms.txt).

## Process
Every public-facing PR: assess SEO impact in the PR template, keep `seo-audit` green, have the SEO
agent or a human review structured data and indexability. New page types must be added to
`seo::eligible_urls` and get an audit test.
