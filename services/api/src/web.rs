//! Server-rendered, crawlable directory pages. Every page has a unique title and description, a
//! self-referencing canonical URL, breadcrumbs, a JSON-LD graph that mirrors visible content, and
//! `noindex` when it does not yet carry useful information (thin-page rule).
mod coverage;
pub(crate) mod listen;
pub(crate) mod playlist_check;
mod studio;

use crate::{AppState, PUBLISHER, REPO_URL, Store};
use axum::{
    Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use openradio_types::{
    AssessmentStatus, Country, County, Frequency, Presence, RadioSystem, Region, last_modified,
};
use serde_json::{Value, json};
use std::fmt::Write;
use std::path::PathBuf;
use std::sync::OnceLock;

/// Brand files under `OPENRADIO_ASSETS` (default: this crate's `assets/`). Each is used only when the
/// file exists, so a missing logo never renders a broken image or a broken link:
/// `brand/logo-mark.svg|png` (header mark, favicon, Organization logo), `brand/og-card.png|jpg`
/// (Open Graph / X card), `fonts/orbitron.woff2`, `fonts/montserrat.woff2` (SIL OFL, self-hosted).
pub struct Brand {
    dir: PathBuf,
    pub mark: Option<String>,
    pub og: Option<(String, Option<(u32, u32)>)>,
    /// Stylesheet with `@font-face` sources only for the font files that exist.
    pub css: String,
    /// Content hash of the stylesheet and script, appended to their URLs so a deploy is never served stale.
    pub ver: String,
}

pub fn brand() -> &'static Brand {
    static B: OnceLock<Brand> = OnceLock::new();
    B.get_or_init(|| {
        let dir = std::env::var_os("OPENRADIO_ASSETS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let mark = if dir.join("brand/logo-mark.svg").is_file() {
            Some("/assets/brand/logo-mark.svg".to_string())
        } else if dir.join("brand/logo-mark.png").is_file() || cfg!(target_arch = "wasm32") {
            Some("/assets/brand/logo-mark.png".to_string())
        } else {
            None
        };
        let og_file = if dir.join("brand/og-card.png").is_file() {
            Some("brand/og-card.png")
        } else if dir.join("brand/og-card.jpg").is_file() || cfg!(target_arch = "wasm32") {
            Some("brand/og-card.jpg")
        } else {
            None
        };
        let og = og_file.map(|name| {
            let size = image_size(&dir.join(name)).or_else(|| {
                cfg!(target_arch = "wasm32").then(|| image_size_bytes(EMBEDDED_OG_CARD)).flatten()
            });
            (format!("/assets/{name}"), size)
        });
        let font = |name: &str, file: &str, w: &str| {
            let url = if dir.join("fonts").join(file).is_file() { format!(",url(/assets/fonts/{file}) format(\"woff2\")") } else { String::new() };
            format!("@font-face{{font-family:\"{name}\";src:local(\"{name}\"){url};font-weight:{w};font-display:swap}}
")
        };
        let css = font("Orbitron", "orbitron.woff2", "400 900") + &font("Montserrat", "montserrat.woff2", "100 900") + CSS;
        // FNV-1a: stable across builds, unlike the std hasher.
        let ver = format!(
            "{:08x}",
            css.bytes().chain(JS.bytes()).fold(0x811c_9dc5_u32, |h, b| (h ^ u32::from(b)).wrapping_mul(0x0100_0193))
        );
        Brand { dir, mark, og, css, ver }
    })
}

// These two files are embedded in the Worker Wasm: Cloudflare has no local filesystem.
const EMBEDDED_LOGO_MARK: &[u8] = include_bytes!("../assets/brand/logo-mark.png");
const EMBEDDED_OG_CARD: &[u8] = include_bytes!("../assets/brand/og-card.jpg");

/// Read PNG or JPEG dimensions for Open Graph metadata.
fn image_size(path: &std::path::Path) -> Option<(u32, u32)> {
    let bytes = std::fs::read(path).ok()?;
    image_size_bytes(&bytes)
}

fn image_size_bytes(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() >= 24 && &bytes[..8] == b"\x89PNG\r\n\x1a\n" {
        let n = |i: usize| u32::from_be_bytes([bytes[i], bytes[i + 1], bytes[i + 2], bytes[i + 3]]);
        return Some((n(16), n(20)));
    }
    jpeg_size(bytes)
}

/// Find a JPEG Start Of Frame marker (baseline or progressive) without decoding the image.
fn jpeg_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[..2] != [0xff, 0xd8] {
        return None;
    }
    let mut i = 2;
    while i + 3 < bytes.len() {
        if bytes[i] != 0xff {
            i += 1;
            continue;
        }
        while i < bytes.len() && bytes[i] == 0xff {
            i += 1;
        }
        let marker = *bytes.get(i)?;
        i += 1;
        if marker == 0xd9 || marker == 0xda {
            break;
        }
        if marker == 0x01 || (0xd0..=0xd7).contains(&marker) {
            continue;
        }
        let length = u16::from_be_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]) as usize;
        if length < 2 || i + length > bytes.len() {
            return None;
        }
        if matches!(marker, 0xc0..=0xc3 | 0xc5..=0xc7 | 0xc9..=0xcb | 0xcd..=0xcf) {
            if length < 7 {
                return None;
            }
            let height = u16::from_be_bytes([bytes[i + 3], bytes[i + 4]]) as u32;
            let width = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
            return Some((width, height));
        }
        i += length;
    }
    None
}

async fn asset(Path((dir, file)): Path<(String, String)>) -> Response {
    let ok_name = !file.starts_with('.')
        && file
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'));
    let ctype = match file.rsplit('.').next().unwrap_or("") {
        "png" => "image/png",
        "svg" => "image/svg+xml",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "ico" => "image/x-icon",
        "woff2" => "font/woff2",
        _ => "",
    };
    if !["brand", "fonts"].contains(&dir.as_str()) || !ok_name || ctype.is_empty() {
        return missing();
    }
    let bytes = std::fs::read(brand().dir.join(&dir).join(&file)).ok().or_else(|| {
        if cfg!(target_arch = "wasm32") {
            match (dir.as_str(), file.as_str()) {
                ("brand", "logo-mark.png") => Some(EMBEDDED_LOGO_MARK.to_vec()),
                ("brand", "og-card.jpg") => Some(EMBEDDED_OG_CARD.to_vec()),
                _ => None,
            }
        } else {
            None
        }
    });
    match bytes {
        Some(bytes) => (
            [
                (header::CONTENT_TYPE, ctype),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        None => missing(),
    }
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(home))
        .route("/coverage/", get(coverage::explore))
        .route("/coverage/compare/", get(coverage::compare))
        .route("/countries/", get(countries))
        .route("/countries/{country}/", get(country))
        .route("/countries/{country}/{region}/", get(region))
        .route("/countries/{country}/{region}/{county}/", get(county))
        .route("/systems/", get(systems))
        .route("/systems/{slug}/", get(system))
        .route("/licenses/{callsign}/", get(license))
        .merge(studio::routes())
        .merge(playlist_check::routes())
        .merge(listen::routes())
        .route("/api/docs/", get(api_docs))
        .route("/about/sources/", get(sources))
        .route("/search/", get(search))
        .route(
            "/assets/site.js",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
                        (header::CACHE_CONTROL, "public, max-age=3600"),
                    ],
                    JS,
                )
            }),
        )
        .route(
            "/assets/site.css",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/css; charset=utf-8"),
                        (header::CACHE_CONTROL, "public, max-age=3600"),
                    ],
                    brand().css.as_str(),
                )
            }),
        )
        .route("/assets/{dir}/{file}", get(asset))
        .fallback(|| async { missing() })
}

pub fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub struct Page {
    pub title: String,
    pub desc: String,
    pub path: String,
    pub crumbs: Vec<(String, String)>,
    pub index: bool,
    pub body: String,
    /// Page-specific JSON-LD nodes, added to the shared @graph.
    pub ld: Vec<Value>,
    pub modified: Option<String>,
}

pub fn render(st: &Store, p: Page) -> Html<String> {
    let base = &st.base_url;
    let canonical = format!("{base}{}", p.path);
    let crumbs: Vec<Value> = p.crumbs.iter().enumerate()
        .map(|(i, (n, u))| json!({"@type": "ListItem", "position": i + 1, "name": n, "item": format!("{base}{u}")})).collect();
    let mut graph = vec![
        json!({"@type": "Organization", "@id": format!("{base}/#publisher"), "name": PUBLISHER, "url": "https://github.com/foulfoxhacks", "sameAs": [REPO_URL],
               "logo": brand().mark.as_ref().map(|m| format!("{base}{m}"))}),
        json!({"@type": "WebSite", "@id": format!("{base}/#website"), "url": format!("{base}/"), "name": "Open-Radio Network",
               "publisher": {"@id": format!("{base}/#publisher")}, "inLanguage": "en",
               "image": brand().og.as_ref().map(|(u, _)| format!("{base}{u}")),
               "potentialAction": {"@type": "SearchAction",
                   "target": {"@type": "EntryPoint", "urlTemplate": format!("{base}/search/?q={{search_term_string}}")},
                   "query-input": "required name=search_term_string"}}),
        json!({"@type": "WebPage", "@id": canonical, "url": canonical, "name": p.title, "description": p.desc, "inLanguage": "en",
               "isPartOf": {"@id": format!("{base}/#website")}, "publisher": {"@id": format!("{base}/#publisher")},
               "breadcrumb": {"@id": format!("{canonical}#breadcrumb")}, "dateModified": p.modified}),
        json!({"@type": "BreadcrumbList", "@id": format!("{canonical}#breadcrumb"), "itemListElement": crumbs}),
    ];
    graph.extend(p.ld);
    // Drop null members so the graph contains only facts we actually have.
    for node in graph.iter_mut() {
        if let Some(o) = node.as_object_mut() {
            o.retain(|_, v| !v.is_null())
        }
    }
    let ld = serde_json::to_string(&json!({"@context": "https://schema.org", "@graph": graph}))
        .unwrap()
        .replace("</", "<\\/");
    let nav: Vec<String> = p
        .crumbs
        .iter()
        .map(|(n, u)| format!(r#"<a href="{}">{}</a>"#, esc(u), esc(n)))
        .collect();
    let (t, d) = (esc(&p.title), esc(&p.desc));
    let b = brand();
    let icon = b.mark.as_ref().map_or(String::new(), |m| {
        let mime = if m.ends_with(".svg") { "image/svg+xml" } else { "image/png" };
        format!(r#"<link rel="icon" type="{mime}" href="{m}"><link rel="apple-touch-icon" href="{m}">"#)
    });
    let mark = b.mark.as_ref().map_or(LOGO.to_string(), |m| {
        format!(r#"<img class="mark" src="{m}" alt="Open-Radio Network logo" width="38" height="38">"#)
    });
    let (card, social) = match &b.og {
        Some((u, size)) => {
            let mime = if u.ends_with(".jpg") || u.ends_with(".jpeg") { "image/jpeg" } else { "image/png" };
            (
                "summary_large_image",
                format!(
                    r#"<meta property="og:image" content="{base}{u}"><meta property="og:image:secure_url" content="{base}{u}"><meta property="og:image:type" content="{mime}">{}<meta property="og:image:alt" content="Open-Radio Network cyan, blue and violet emblem with the full wordmark on a dark navy background"><meta name="twitter:image" content="{base}{u}"><meta name="twitter:image:alt" content="Open-Radio Network logo and wordmark">"#,
                    size.map_or(String::new(), |(w, h)| format!(
                        r#"<meta property="og:image:width" content="{w}"><meta property="og:image:height" content="{h}">"#
                    ))
                ),
            )
        }
        None => ("summary", String::new()),
    };
    let page_title = if p.path == "/" { t.clone() } else { format!("{t} · Open-Radio Network") };
    Html(format!(
        r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{page_title}</title>
<meta name="description" content="{d}">
<link rel="canonical" href="{canonical}">{robots}
<meta name="author" content="{PUBLISHER}"><meta name="publisher" content="{PUBLISHER}">
<meta property="og:type" content="website"><meta property="og:site_name" content="Open-Radio Network"><meta property="og:locale" content="en_US"><meta property="og:title" content="{t}"><meta property="og:description" content="{d}"><meta property="og:url" content="{canonical}">
<meta name="twitter:card" content="{card}"><meta name="twitter:title" content="{t}"><meta name="twitter:description" content="{d}">{social}
<meta name="theme-color" content="#0B1B3D">{icon}
<link rel="stylesheet" href="/assets/site.css?v={ver}"><link rel="alternate" type="text/plain" title="LLM summary" href="/llms.txt">
<script type="application/ld+json">{ld}</script><script src="/assets/site.js?v={ver}" defer></script></head>
<body><a class="skip" href="#main">Skip to content</a>
<header class="bar"><div class="bar-in"><a class="brand" href="/" aria-label="Open-Radio Network home">{logo}<span class="wm"><span class="wm1">OpenRadio</span><span class="wm1">Network</span></span></a><span class="tag">The open scanner radio &amp; frequency resource</span>
<nav class="nav" aria-label="Primary">{menu}</nav>
{header_search}</div></header>
<div class="page">{nav}
<main id="main"{home_class}>{heading}
{body}</main></div>
<footer class="site-foot"><div class="foot-in"><div class="foot-brand"><a class="brand" href="/">{logo}<span class="wm"><span class="wm1">OpenRadio</span><span class="wm1">Network</span></span></a><p>A free, open, community-maintained scanner radio and frequency reference for the United States. Every record shows its source and verification status.</p><a class="foot-gh" href="{REPO_URL}">{gh} Open source on GitHub →</a></div>
<div><h2>Database</h2><ul><li><a href="/systems/">Radio systems</a></li><li><a href="/countries/">Directory by state</a></li><li><a href="/coverage/">Coverage explorer</a></li><li><a href="/listen/">Live audio</a></li><li><a href="/search/?q=43215">ZIP and city search</a></li></ul></div>
<div><h2>Tools</h2><ul><li><a href="/tools/sdrtrunk/">SDRTrunk Studio</a></li><li><a href="/tools/sdrtrunk/check/">Playlist checker</a></li><li><a href="/coverage/compare/">Compare counties</a></li><li><a href="/favorites/">Favorites</a></li></ul></div>
<div><h2>Developers</h2><ul><li><a href="/api/docs/">API documentation</a></li><li><a href="/api/v1/openapi.json">OpenAPI specification</a></li><li><a href="/llms.txt">llms.txt</a></li><li><a href="/sitemap.xml">Sitemap</a></li></ul></div>
<div><h2>About</h2><ul><li><a href="/about/sources/">Sources &amp; policy</a></li><li><a href="{REPO_URL}/blob/main/ROADMAP.md">Roadmap</a></li><li><a href="{REPO_URL}/blob/main/LICENSE">License (AGPL-3.0)</a></li><li><a href="{REPO_URL}/issues/new?template=data-correction.yml" rel="nofollow">Report a correction</a></li></ul></div></div>
<div class="foot-base"><p>Published by {PUBLISHER}. Not affiliated with any government agency; always confirm operational details with the agency concerned.</p></div></footer>
</body></html>"##,
        robots = if p.index {
            "\n<meta name=\"robots\" content=\"index,follow,max-image-preview:large\">"
        } else {
            "\n<meta name=\"robots\" content=\"noindex,follow\">"
        },
        page_title,
        header_search = if p.path == "/" || p.path == "/search/" {
            String::new()
        } else {
            r#"<form class="q" action="/search/" role="search"><input type="search" name="q" placeholder="ZIP, city, county or frequency…" aria-label="Search the directory"></form>"#.to_string()
        },
        nav = if p.path == "/" {
            String::new()
        } else {
            format!(
                r#"<nav class="crumbs" aria-label="Breadcrumb">{}</nav>"#,
                nav.join("")
            )
        },
        home_class = if p.path == "/" {
            r#" class="home-page""#
        } else {
            ""
        },
        heading = if p.path == "/" {
            String::new()
        } else {
            format!("<h1>{t}</h1>")
        },
        body = p.body,
        logo = mark,
        ver = b.ver,
        gh = GH_ICON,
        menu = menu(&p.path),
    ))
}

const LOGO: &str = r##"<svg class="logo" viewBox="0 0 40 40" fill="none" stroke="currentColor" stroke-width="2.4" stroke-linecap="round" aria-hidden="true"><path d="M13.5 13.5a9 9 0 0 0 0 13M26.5 13.5a9 9 0 0 1 0 13M8.5 8.5a16 16 0 0 0 0 23M31.5 8.5a16 16 0 0 1 0 23"/><circle cx="20" cy="17" r="3" fill="currentColor" stroke="none"/><path d="M20 20.5 15 36M20 20.5 25 36M16.6 31h6.8" stroke="#FFFFFF"/></svg>"##;
const GH_ICON: &str = r#"<svg width="18" height="18" viewBox="0 0 16 16" fill="currentColor" aria-hidden="true"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38v-1.33c-2.23.48-2.7-1.07-2.7-1.07-.36-.92-.89-1.17-.89-1.17-.73-.5.05-.49.05-.49.8.06 1.23.83 1.23.83.72 1.22 1.87.87 2.33.66.07-.52.28-.87.5-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.6 7.6 0 0 1 4 0c1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48v2.2c0 .21.15.46.55.38A8 8 0 0 0 16 8c0-4.42-3.58-8-8-8"/></svg>"#;

/// Primary navigation with icons; marks the current section.
fn menu(path: &str) -> String {
    const ITEMS: &[(&str, &str, &str)] = &[
        (
            "/",
            "Home",
            r#"<path d="M3 11.5 12 4l9 7.5M5.5 9.5V20h13V9.5"/>"#,
        ),
        (
            "/countries/",
            "Directory",
            r#"<ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/>"#,
        ),
        (
            "/coverage/",
            "Coverage",
            r#"<path d="M9 4 3 6.5v13.5L9 17.5l6 2.5 6-2.5V4L15 6.5 9 4ZM9 4v13.5M15 6.5V20"/>"#,
        ),
        (
            "/systems/",
            "Systems",
            r#"<path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13"/><circle cx="12" cy="12" r="1.6"/>"#,
        ),
        (
            "/listen/",
            "Listen",
            r#"<path d="M4 15v-3a8 8 0 0 1 16 0v3"/><rect x="3" y="14" width="4.5" height="6.5" rx="1.5"/><rect x="16.5" y="14" width="4.5" height="6.5" rx="1.5"/>"#,
        ),
        (
            "/tools/sdrtrunk/",
            "SDRTrunk",
            r#"<path d="M12 3v12m0 0-4.5-4.5M12 15l4.5-4.5M4 17v3h16v-3"/>"#,
        ),
        (
            "/api/docs/",
            "Developers",
            r#"<path d="m8 7-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14"/>"#,
        ),
        (
            "/about/sources/",
            "Sources",
            r#"<path d="M6 3h9l4 4v14H6zM14.5 3v4.5H19M9 12h7M9 16h7"/>"#,
        ),
    ];
    ITEMS
        .iter()
        .map(|(href, label, icon)| {
            let here = if *href == "/" { path == "/" } else { path.starts_with(href) || (*href == "/api/docs/" && path.starts_with("/api/")) };
            format!(
                r#"<a href="{href}"{}><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">{icon}</svg>{label}</a>"#,
                if here { r#" aria-current="page""# } else { "" }
            )
        })
        .collect()
}

pub fn missing() -> Response {
    let b = brand();
    let logo = b.mark.as_ref().map_or(LOGO.to_string(), |m| {
        format!(r#"<img class="mark" src="{m}" alt="" width="38" height="38">"#)
    });
    let page = format!(
        r##"<!DOCTYPE html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>Not found · Open-Radio Network</title><meta name="robots" content="noindex"><meta name="theme-color" content="#0B1B3D"><link rel="stylesheet" href="/assets/site.css?v={ver}"></head><body>
<header class="bar"><div class="bar-in"><a class="brand" href="/" aria-label="Open-Radio Network home">{logo}<span class="wm"><span class="wm1">OpenRadio</span><span class="wm1">Network</span></span></a><nav class="nav" aria-label="Primary">{menu}</nav></div></header>
<div class="page"><main id="main" class="solo"><h1>Page not found</h1><p class="lede">No page exists at this address. It may have moved, or the link may be mistyped.</p><form class="hero-q" action="/search/" role="search"><input type="search" name="q" placeholder="ZIP, city, county, system, talkgroup or frequency" aria-label="Search the directory"><button type="submit">Search</button></form><p><a href="/">Go to the home page</a> · <a href="/countries/">Browse the directory</a></p></main></div>
<footer class="site-foot"><div class="foot-base"><p>Published by {PUBLISHER}.</p></div></footer></body></html>"##,
        ver = b.ver,
        menu = menu(""),
    );
    (StatusCode::NOT_FOUND, Html(page)).into_response()
}

fn badge<T: serde::Serialize>(v: T) -> String {
    let s = serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(String::from))
        .unwrap_or_default();
    let tone = match s.as_str() {
        "official_source" | "community_confirmed" | "assessed" | "present" => "ok",
        "unverified" | "not_assessed" | "unknown" | "in_progress" | "partial" => "warn",
        "disputed" | "retired" => "bad",
        _ => "neutral",
    };
    format!(
        r#"<span class="badge {tone}">{}</span>"#,
        s.replace('_', " ")
    )
}

fn find_region<'a>(st: &'a Store, c: &str, r: &str) -> Option<(&'a Country, &'a Region)> {
    st.countries
        .iter()
        .find(|x| x.slug == c)
        .and_then(|x| x.regions.iter().find(|y| y.slug == r).map(|y| (x, y)))
}

fn home_crumb() -> (String, String) {
    ("Home".into(), "/".into())
}

/// Percent-encodes a query-string value.
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// Link to a prefilled data-correction issue for one record.
fn contribute(st: &Store, path: &str, title: &str, label: &str) -> String {
    format!(
        r#"<a class="btn" href="{REPO_URL}/issues/new?template=data-correction.yml&amp;title={}&amp;record={}" rel="nofollow">{}</a>"#,
        enc(&format!("[Data]: {title}")),
        enc(&format!("{}{path}", st.base_url)),
        esc(label)
    )
}

/// Live counts for one region, or everything when `region` is None.
struct Stats {
    counties: usize,
    assessed: usize,
    in_progress: usize,
    systems: usize,
    sites: usize,
    talkgroups: usize,
    licenses: usize,
    frequencies: usize,
}
fn stats(st: &Store, region: Option<&str>) -> Stats {
    let inr = |r: &str| region.is_none_or(|x| x == r);
    let ks: Vec<&County> = st.counties.iter().filter(|k| inr(&k.region)).collect();
    let ss: Vec<&RadioSystem> = st.systems.iter().filter(|s| inr(&s.region)).collect();
    let n = |a: AssessmentStatus| ks.iter().filter(|k| k.assessment.status == a).count();
    Stats {
        counties: ks.len(),
        assessed: n(AssessmentStatus::Assessed),
        in_progress: n(AssessmentStatus::InProgress),
        systems: ss.len(),
        sites: ss.iter().map(|s| s.sites.len()).sum(),
        talkgroups: ss.iter().map(|s| s.talkgroups.len()).sum(),
        licenses: lic_sum(st, region).0,
        frequencies: lic_sum(st, region).1,
    }
}

/// Licence and frequency-assignment counts for one region, or nationwide.
fn lic_sum(st: &Store, region: Option<&str>) -> (usize, usize) {
    st.lic
        .summary
        .counties
        .iter()
        .filter(|(k, _)| region.is_none_or(|r| k.split('/').next() == Some(r)))
        .fold((0, 0), |a, (_, c)| (a.0 + c.licenses, a.1 + c.frequencies))
}

fn tiles(items: &[(String, &str)]) -> String {
    let mut s = String::from(r#"<dl class="tiles">"#);
    for (v, k) in items {
        let _ = write!(s, "<div><dt>{k}</dt><dd>{v}</dd></div>");
    }
    s + "</dl>"
}

fn meter(done: usize, total: usize, label: &str) -> String {
    let pct = (done * 100).checked_div(total).unwrap_or(0);
    let max = total.max(1);
    format!(
        r#"<div class="meter"><progress max="{max}" value="{done}" aria-label="{label}">{pct}%</progress><span>{label}: <strong>{done}</strong> of {total} ({pct}%)</span></div>"#
    )
}

/// Key/value fact sheet; rows with an empty value are dropped.
fn facts(rows: &[(&str, String)]) -> String {
    let mut s = String::from(r#"<dl class="facts">"#);
    for (k, v) in rows.iter().filter(|(_, v)| !v.is_empty()) {
        let _ = write!(s, "<div><dt>{k}</dt><dd>{v}</dd></div>");
    }
    s + "</dl>"
}

/// Client-side row filter for table `#target`; hidden until site.js enables it.
fn filter_box(target: &str, hint: &str) -> String {
    format!(
        r#"<input class="filter" type="search" data-filter="{target}" placeholder="{hint}" aria-label="{hint}" hidden>"#
    )
}

fn label<T: serde::Serialize>(v: T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(|s| s.replace('_', " ")))
        .unwrap_or_default()
}

/// `155.730` → `155.73`; None unless the query is a frequency.
fn crate_mhz(q: &str) -> Option<String> {
    let q = q.trim();
    (q.contains('.') && q.parse::<f64>().is_ok())
        .then(|| q.trim_end_matches('0').trim_end_matches('.').to_string())
}

/// FCC radio service codes used by public-safety land-mobile licences.
fn service(code: &str) -> String {
    format!(r#"<abbr title="{}">{code}</abbr>"#, service_name(code))
}
fn service_name(code: &str) -> &'static str {
    match code {
        "PW" => "Public Safety Pool",
        "YW" => "Public Safety Pool, trunked",
        "SG" => "700 MHz conventional",
        "SY" => "700 MHz trunked",
        "SL" => "700 MHz state licence",
        "GP" => "800 MHz conventional",
        "YP" => "800 MHz trunked",
        "GF" => "800 MHz NPSPAC conventional",
        "YF" => "800 MHz NPSPAC trunked",
        "QM" => "220 MHz",
        _ => "",
    }
}

/// FCC class station codes (ULS code definitions, 2024-07-18).
fn station_class(code: &str) -> &'static str {
    match code {
        "FB" => "Base",
        "FB2" => "Mobile relay (repeater)",
        "FB2C" => "Mobile relay, interconnect",
        "FB2S" => "Mobile relay, stand-by",
        "FB2T" => "Mobile relay, temporary",
        "FB4" => "Community repeater",
        "FB8" => "Centralized trunk relay",
        "FBS" => "Base, stand-by",
        "FBT" => "Base, temporary",
        "FX" => "Fixed",
        "FX1" => "Control",
        "FX2" => "Fixed relay",
        "FX3" => "Secondary fixed",
        "FXO" => "Operational fixed",
        "MO" => "Mobile",
        "MO3" => "Mobile/vehicular repeater",
        "MO8" => "Centralized trunk mobile",
        _ => "",
    }
}

/// Voice mode implied by a common emission designator; None when it is not unambiguous.
fn mode(emission: &str) -> Option<&'static str> {
    match emission {
        e if e.ends_with("F3E") => Some("analog FM"),
        "8K10F1E" | "8K10F1D" | "8K10F1W" => Some("P25 Phase 1"),
        "9K80D7W" => Some("P25 Phase 2"),
        e if e.starts_with("7K60FX") => Some("DMR"),
        e if e.starts_with("4K00F1") => Some("NXDN / dPMR"),
        _ => None,
    }
}

fn license_section(
    c: &crate::store::CountyLicenses,
    county: &str,
    sm: &crate::licenses::CountySummary,
    page: usize,
    path: &str,
) -> String {
    let mut rows: Vec<(f64, String)> = Vec::new();
    for l in &c.licenses {
        for f in &l.frequencies {
            let site = l
                .locations
                .iter()
                .find(|x| x.number == f.location)
                .and_then(|x| x.city.as_deref())
                .unwrap_or("");
            let modes: std::collections::BTreeSet<&str> =
                f.emission.iter().filter_map(|e| mode(e)).collect();
            let class = station_class(&f.class);
            rows.push((
                f.mhz.parse().unwrap_or(0.0),
                format!(
                    r#"<tr><td>{}</td><td>{}</td><td>{}</td><td>{}{}</td><td>{}</td><td>{}{}</td><td>{}</td></tr>"#,
                    esc(&f.mhz),
                    esc(&l.licensee),
                    lic_link(&l.callsign),
                    service(&l.service),
                    if l.trunked { r#" <span class="badge neutral">trunked</span>"# } else { "" },
                    if class.is_empty() { esc(&f.class) } else { format!(r#"<abbr title="{class}">{}</abbr> {class}"#, esc(&f.class)) },
                    modes.into_iter().collect::<Vec<_>>().join(", "),
                    if f.emission.is_empty() { String::new() } else { format!(r#" <span class="meta">{}</span>"#, esc(&f.emission.join(" "))) },
                    esc(site)
                ),
            ));
        }
    }
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    format!(
        r#"<h2 id="licences">FCC public-safety licences ({n})</h2><p>Active public-safety land-mobile licences in the FCC Universal Licensing System with a transmitter site in {county} (weekly file of {as_of}): {n} licence(s), {nf} frequency assignment(s), {trunked} trunked. A licence shows that a frequency is authorised at a site, not that it is in use or what it carries. Modes are read from the FCC emission designator where it is unambiguous.</p>{filter}<div class="scroll"><table id="lic"><thead><tr><th scope="col">MHz</th><th scope="col">Licensee</th><th scope="col">Callsign</th><th scope="col">Service</th><th scope="col">Station class</th><th scope="col">Mode / emission</th><th scope="col">Site</th></tr></thead><tbody>{rows}</tbody></table></div>{pager}<p class="meta">Source: FCC Universal Licensing System public access files (l_LMpriv). Licences held by individuals and all contact details are excluded.</p>"#,
        n = sm.licenses,
        nf = sm.frequencies,
        trunked = sm.trunked,
        pager = if sm.pages > 1 {
            format!(
                r#"<nav class="pager" aria-label="Licence pages"><span>Licence page {page} of {}</span> {}</nav>"#,
                sm.pages,
                (1..=sm.pages)
                    .map(|i| match i {
                        _ if i == page => format!("<b>{i}</b>"),
                        1 => format!(r##"<a href="{path}#licences">1</a>"##),
                        _ =>
                            format!(r##"<a href="{path}?lp={i}#licences" rel="nofollow">{i}</a>"##),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            )
        } else {
            String::new()
        },
        county = esc(county),
        as_of = esc(&c.as_of),
        filter = filter_box("lic", "Filter by frequency, licensee, callsign or mode"),
        rows = rows.into_iter().map(|r| r.1).collect::<String>()
    )
}

fn lic_link(callsign: &str) -> String {
    format!(
        r#"<a href="{}">{}</a>"#,
        Store::license_path(callsign),
        esc(callsign)
    )
}

/// Frequency rows for one licence: MHz, station class, mode, site.
fn license_rows(
    l: &crate::store::License,
    f: impl Fn(&crate::store::LicenseFrequency) -> bool,
) -> (usize, String) {
    let mut n = 0;
    let mut out = String::new();
    for x in l.frequencies.iter().filter(|x| f(x)) {
        n += 1;
        let site = l.locations.iter().find(|y| y.number == x.location);
        let modes: std::collections::BTreeSet<&str> =
            x.emission.iter().filter_map(|e| mode(e)).collect();
        let class = station_class(&x.class);
        let _ = write!(
            out,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{} {}</td></tr>",
            esc(&x.mhz),
            if class.is_empty() {
                esc(&x.class)
            } else {
                format!(r#"<abbr title="{class}">{}</abbr> {class}"#, esc(&x.class))
            },
            modes.into_iter().collect::<Vec<_>>().join(", "),
            esc(&x.emission.join(" ")),
            x.location,
            esc(site.and_then(|y| y.city.as_deref()).unwrap_or(""))
        );
    }
    (n, out)
}

async fn license(State(st): State<AppState>, Path(cs): Path<String>) -> Response {
    let up = cs.to_uppercase();
    if cs != up.to_lowercase() {
        return missing();
    }
    let Some((l, keys)) = st.lic.callsign(&up).await else {
        return missing();
    };
    let path = Store::license_path(&up);
    let as_of = st.lic.summary.as_of.clone();
    let places: Vec<&County> = keys
        .iter()
        .filter_map(|k| k.split_once('/'))
        .filter_map(|(r, c)| st.county(r, c))
        .collect();
    let counties: Vec<String> = places
        .iter()
        .map(|k| {
            format!(
                r#"<a href="{}#licences">{}</a>"#,
                st.county_path(k),
                esc(&k.display_name())
            )
        })
        .collect();
    let region = places.first().and_then(|k| st.region(&k.region));
    let mhz: std::collections::BTreeSet<&str> =
        l.frequencies.iter().map(|f| f.mhz.as_str()).collect();
    let svc = service(&l.service);
    let mut body = format!(
        r#"<p class="lede">{cs} is an FCC {svc} licence held by {who}{trunk}. The FCC Universal Licensing System lists {nl} transmitter site(s) and {nf} frequency assignment(s) ({nd} distinct frequencies) for it{inr}. A licence authorises a frequency at a site; it does not show that the frequency is in use or what it carries.</p>"#,
        cs = esc(&up),
        who = esc(&l.licensee),
        trunk = if l.trunked {
            ", authorised for trunked operation"
        } else {
            ""
        },
        nl = l.locations.len(),
        nf = l.frequencies.len(),
        nd = mhz.len(),
        inr = region
            .map(|(_, r)| format!(" in {}", esc(&r.name)))
            .unwrap_or_default(),
    );
    body.push_str(&facts(&[
        ("Callsign", esc(&up)),
        ("Licensee", esc(&l.licensee)),
        ("Radio service", svc.clone()),
        ("Trunked", if l.trunked { "yes" } else { "no" }.into()),
        ("Granted", esc(l.granted.as_deref().unwrap_or("not listed"))),
        ("Expires", esc(l.expires.as_deref().unwrap_or("not listed"))),
        (
            "Counties",
            if counties.is_empty() {
                "none".into()
            } else {
                counties.join(", ")
            },
        ),
        (
            "FCC file",
            format!("l_LMpriv, weekly file of {}", esc(&as_of)),
        ),
    ]));
    let _ = write!(
        body,
        r#"<h2>Transmitter sites ({})</h2><div class="scroll"><table><thead><tr><th scope="col">Location</th><th scope="col">City</th><th scope="col">Coordinates</th><th scope="col">Frequencies</th></tr></thead><tbody>"#,
        l.locations.len()
    );
    for x in &l.locations {
        let n = l
            .frequencies
            .iter()
            .filter(|f| f.location == x.number)
            .count();
        let coord = match (x.lat, x.lon) {
            (Some(a), Some(o)) => format!(
                r#"<a href="https://www.openstreetmap.org/?mlat={a:.5}&amp;mlon={o:.5}#map=13/{a:.5}/{o:.5}">{a:.5}, {o:.5}</a>"#
            ),
            _ => "not listed".into(),
        };
        let _ = write!(
            body,
            "<tr><td>{}</td><td>{}</td><td>{coord}</td><td>{n}</td></tr>",
            x.number,
            esc(x.city.as_deref().unwrap_or(""))
        );
    }
    body.push_str("</tbody></table></div>");
    let (n, rows) = license_rows(&l, |_| true);
    let _ = write!(
        body,
        r#"<h2>Frequencies ({n})</h2>{}<div class="scroll"><table id="freqs"><thead><tr><th scope="col">MHz</th><th scope="col">Station class</th><th scope="col">Mode</th><th scope="col">Emission</th><th scope="col">Location</th></tr></thead><tbody>{rows}</tbody></table></div>"#,
        filter_box("freqs", "Filter by frequency, class or mode")
    );
    let _ = write!(
        body,
        r#"<p class="meta">Source: FCC Universal Licensing System public access files (l_LMpriv, {}). Contact details are excluded. Search the FCC record by callsign at <a href="https://wireless2.fcc.gov/UlsApp/UlsSearch/searchLicense.jsp">wireless2.fcc.gov</a>.</p>{}"#,
        esc(&as_of),
        contribute(
            &st,
            &path,
            &format!("FCC licence {up}"),
            "Report a correction"
        )
    );
    let mut crumbs = vec![home_crumb()];
    if let Some((c, r)) = region {
        crumbs.push((c.name.clone(), Store::country_path(c)));
        crumbs.push((r.name.clone(), Store::region_path(c, r)));
    }
    crumbs.push((up.clone(), path.clone()));
    let title = format!("{up}: {} FCC licence", l.licensee);
    let desc = format!(
        "FCC {} licence {up} held by {}: {} site(s), {} frequencies{}.",
        service_name(&l.service),
        l.licensee,
        l.locations.len(),
        mhz.len(),
        if mhz.is_empty() {
            String::new()
        } else {
            format!(
                " including {}",
                mhz.iter().take(4).copied().collect::<Vec<_>>().join(", ")
            )
        }
    );
    render(&st, Page {
        title,
        desc,
        path,
        crumbs,
        index: true,
        body,
        ld: vec![json!({"@type": "Dataset", "name": format!("FCC licence {up}"), "creator": {"@type": "GovernmentOrganization", "name": "Federal Communications Commission"}, "isBasedOn": "https://www.fcc.gov/uls/transactions/daily-weekly", "temporalCoverage": as_of})],
        modified: Some(as_of),
    })
    .into_response()
}

const LEVELS: [(&str, &str, &str); 5] = [
    (
        "official_source",
        "ok",
        "Matches an official agency publication or an FCC licence record that is cited on the record.",
    ),
    (
        "community_confirmed",
        "ok",
        "Independently confirmed by community contributors; no official publication cited yet.",
    ),
    (
        "unverified",
        "warn",
        "Entered from a cited source but not yet checked against an official publication or by a second contributor.",
    ),
    (
        "disputed",
        "bad",
        "Contributors have reported conflicting evidence. Read the sources before relying on it.",
    ),
    (
        "retired",
        "bad",
        "No longer in service. Kept so that old playlists and links still resolve.",
    ),
];
const STATUSES: [(&str, &str); 3] = [
    (
        "not_assessed",
        "Nobody has reviewed this county yet. The directory makes no claim about which systems serve it.",
    ),
    (
        "in_progress",
        "A contributor is reviewing official publications and licence records for this county.",
    ),
    (
        "assessed",
        "Statewide-system participation and independent systems have been checked, with a citation for each answer.",
    ),
];
const SEARCH_FORM: &str = r#"<form class="hero-q" action="/search/" role="search"><input type="search" name="q" value="{q}" placeholder="ZIP, city, county, system, talkgroup or frequency" aria-label="Search the directory" maxlength="80" required><button>Search</button></form>"#;

const HOME_TITLE: &str = "Open-Radio Network | Public Radio Systems & Frequencies";

async fn home(State(st): State<AppState>) -> Html<String> {
    let all = stats(&st, None);
    let started = all.assessed + all.in_progress;
    let region_name = |code: &str| {
        st.countries
            .iter()
            .flat_map(|c| &c.regions)
            .find(|r| r.code == code)
            .map_or_else(|| code.to_string(), |r| r.name.clone())
    };
    let mut nets: Vec<(String, &RadioSystem)> = st
        .systems
        .iter()
        .filter(|s| s.scope == "statewide")
        .map(|s| (region_name(&s.region), s))
        .collect();
    nets.sort_by(|a, b| a.0.cmp(&b.0));

    // Hero
    let mut body = format!(
        r#"<section class="fp-hero" aria-labelledby="home-title"><div class="fp-hero-in">
<h1 id="home-title">Public radio systems. <span>Open to everyone.</span></h1>
<p class="fp-sub">A free, community-maintained radio directory built on public records and official sources, with FCC licence data, documented systems and an open API.</p>
<ul class="fp-checks"><li>FCC licences for every US county</li><li>Trunked systems and talkgroups</li><li>Open API</li><li>No paywall, no account</li></ul>
{search}
<p class="fp-examples"><span>Try:</span>{examples}</p></div></section>"#,
        search = SEARCH_FORM.replace("{q}", ""),
        examples = [
            ("Franklin County", "Franklin County"),
            ("MARCS", "MARCS"),
            ("STARCOM21", "STARCOM21"),
            ("155.475 MHz", "155.475"),
            ("WPKY337", "WPKY337"),
            ("ZIP 43215", "43215"),
            ("Columbus, OH", "Columbus, OH"),
        ]
        .iter()
        .map(|(label, q)| format!(r#"<a href="/search/?q={}">{}</a>"#, enc(q), esc(label)))
        .collect::<String>(),
    );

    // Map + statewide networks
    let _ = write!(
        body,
        r#"<div class="fp-row fp-row-map"><section class="fp-card" aria-labelledby="map-title"><header class="fp-head"><h2 id="map-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 21s-7-6.2-7-11.5a7 7 0 0 1 14 0C19 14.8 12 21 12 21Z"/><circle cx="12" cy="9.5" r="2.5"/></svg></span>Browse by location</h2><p>Select a state for its counties, systems and FCC licences. Colour shows county research progress.</p></header>{}</section>
<section class="fp-card" aria-labelledby="nets-title"><header class="fp-head"><h2 id="nets-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13"/><circle cx="12" cy="12" r="1.6"/></svg></span>Statewide networks</h2><p>{} states with a shared public-safety radio network, each cited to the state agency behind it.</p></header><ul class="fp-nets">"#,
        match st.geo.us_map().await {
            Some(m) => us_geo_map(&st, &m),
            None => us_tile_map(&st),
        },
        nets.len()
    );
    for (state, s) in &nets {
        let proto = if s.protocol == openradio_types::Protocol::Unknown {
            "Protocol not yet recorded".to_string()
        } else {
            esc(s.protocol.label())
        };
        let _ = write!(
            body,
            r#"<li><a href="{}"><span class="fp-net-st">{}</span><strong>{}</strong><span class="fp-net-p">{}</span></a></li>"#,
            Store::system_path(s),
            esc(state),
            esc(&s.name),
            proto
        );
    }
    body.push_str(r#"</ul><p class="fp-more"><a href="/systems/">All radio systems →</a></p></section></div>"#);

    // Explore the database
    let _ = write!(
        body,
        r#"<section class="fp-card" aria-labelledby="db-title"><header class="fp-head fp-head-row"><h2 id="db-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><ellipse cx="12" cy="6" rx="8" ry="3"/><path d="M4 6v6c0 1.7 3.6 3 8 3s8-1.3 8-3V6M4 12v6c0 1.7 3.6 3 8 3s8-1.3 8-3v-6"/></svg></span>Explore the database</h2><p>Every figure below is a live count from the published data.</p></header><ul class="fp-cats">
<li><a href="/search/?q=155.475"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M2 12h3l2.5-6 4 13 3.5-10 2 3H22"/></svg></span><strong>{}</strong><span>Licensed frequencies</span><small>Search any frequency in MHz</small></a></li>
<li><a href="/search/?q=WPKY337"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="3" y="5" width="18" height="14" rx="2"/><circle cx="9" cy="11" r="2.2"/><path d="M5.8 16c.6-1.6 1.8-2.4 3.2-2.4s2.6.8 3.2 2.4M14.5 10h4M14.5 13.5h3"/></svg></span><strong>{}</strong><span>FCC licences</span><small>Public-safety licences by callsign</small></a></li>
<li><a href="/systems/"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13"/><circle cx="12" cy="12" r="1.6"/></svg></span><strong>{}</strong><span>Radio systems</span><small>Trunked and statewide networks</small></a></li>
{}
<li><a href="/coverage/"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M9 4 3 6.5v13.5L9 17.5l6 2.5 6-2.5V4L15 6.5 9 4ZM9 4v13.5M15 6.5V20"/></svg></span><strong>{}</strong><span>Counties</span><small>Every US county equivalent tracked</small></a></li>
<li><a href="/about/sources/"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M6 3h9l4 4v14H6zM14.5 3v4.5H19M9 12h7M9 16h7"/></svg></span><strong>{}</strong><span>Sources</span><small>Registry of cited publishers</small></a></li>
</ul></section>
<ul class="fp-values" aria-label="Project principles"><li><span class="v-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 21s-8-4.6-8-11a4.5 4.5 0 0 1 8-2.8A4.5 4.5 0 0 1 20 10c0 6.4-8 11-8 11Z"/></svg></span><span><strong>Free and open</strong>No paywall, no account, no advertising.</span></li><li><span class="v-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3 4.5 6v5.5c0 4.6 3.2 8.2 7.5 9.5 4.3-1.3 7.5-4.9 7.5-9.5V6L12 3Z"/><path d="m8.8 12 2.2 2.2 4.4-4.4"/></svg></span><span><strong>Source-cited</strong>Every record names its publisher and verification status.</span></li><li><span class="v-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m8 7-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14"/></svg></span><span><strong>Open data API</strong>JSON for every record, with no key required.</span></li><li><span class="v-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="6" cy="5" r="2.2"/><circle cx="6" cy="19" r="2.2"/><circle cx="18" cy="7" r="2.2"/><path d="M6 7.2v9.6M18 9.2c0 5-6 3.3-11 7.6"/></svg></span><span><strong>Open source</strong>AGPL-3.0 source code on GitHub.</span></li></ul>"#,
        num(all.frequencies),
        num(all.licenses),
        num(all.systems),
        if all.talkgroups > 0 {
            format!(
                r#"<li><a href="/systems/"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M3 12V4h8l9 9-8 8-9-9Z"/><circle cx="7.5" cy="8.5" r="1.4"/></svg></span><strong>{}</strong><span>Talkgroups</span><small>Decimal and hex IDs with aliases</small></a></li>"#,
                num(all.talkgroups)
            )
        } else {
            format!(
                r#"<li><a href="/systems/"><span class="cat-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M8.5 8.5a5 5 0 0 0 0 7M15.5 8.5a5 5 0 0 1 0 7M5.5 5.5a9 9 0 0 0 0 13M18.5 5.5a9 9 0 0 1 0 13"/><circle cx="12" cy="12" r="1.6"/></svg></span><strong>{}</strong><span>Statewide networks</span><small>Shared first-responder networks</small></a></li>"#,
                nets.len()
            )
        },
        num(all.counties),
        num(st.registry.sources.len()),
    );

    // Recent updates + research progress
    let mut updates: Vec<(String, String, String, String)> = Vec::new();
    if !st.lic.summary.as_of.is_empty() {
        updates.push((
            st.lic.summary.as_of.clone(),
            "United States".into(),
            format!(
                "FCC licence data refreshed: {} licences, {} frequency assignments",
                num(all.licenses),
                num(all.frequencies)
            ),
            String::new(),
        ));
    }
    let sys_date = |s: &RadioSystem| {
        s.provenance
            .iter()
            .map(|p| {
                p.verified_at
                    .clone()
                    .unwrap_or_else(|| p.observed_at.clone())
            })
            .max()
            .unwrap_or_default()
    };
    let mut by_date: std::collections::BTreeMap<String, Vec<&RadioSystem>> =
        std::collections::BTreeMap::new();
    for s in &st.systems {
        if s.scope == "statewide" {
            by_date.entry(sys_date(s)).or_default().push(s);
        } else {
            updates.push((
                sys_date(s),
                region_name(&s.region),
                format!("System recorded: {}", s.name),
                Store::system_path(s),
            ));
        }
    }
    for (date, list) in by_date {
        let mut codes: Vec<&str> = list
            .iter()
            .map(|s| s.region.trim_start_matches("US-"))
            .collect();
        codes.sort_unstable();
        updates.push((
            date,
            if codes.len() == 1 {
                region_name(&list[0].region)
            } else {
                format!("{} states", codes.len())
            },
            format!(
                "Statewide networks recorded from official state pages: {}",
                codes.join(", ")
            ),
            "/systems/".into(),
        ));
    }
    for k in st.counties.iter().filter(|k| {
        k.assessment.status != AssessmentStatus::NotAssessed
            && !k
                .assessment
                .sources
                .iter()
                .any(|p| p.source_id == "us-state-gov")
    }) {
        let label = if k.assessment.status == AssessmentStatus::Assessed {
            "assessed"
        } else {
            "research in progress"
        };
        updates.push((
            k.assessment.assessed_at.clone().unwrap_or_default(),
            format!(
                "{}, {}",
                k.display_name(),
                k.region.trim_start_matches("US-")
            ),
            format!("County-level sources cited; {label}"),
            st.county_path(k),
        ));
    }
    updates.sort_by(|a, b| b.0.cmp(&a.0));
    body.push_str(r#"<div class="fp-row fp-row-upd"><section class="fp-card fp-upd" aria-labelledby="upd-title"><header class="fp-head fp-head-row"><h2 id="upd-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="12" cy="12" r="9"/><path d="M12 7v5l3.5 2"/></svg></span>Recent database updates</h2><a href="/systems/">View all systems →</a></header><div class="fp-table"><table><thead><tr><th scope="col">Date</th><th scope="col">Location</th><th scope="col">Update</th></tr></thead><tbody>"#);
    for (date, loc, text, href) in updates.iter().take(9) {
        let text = if href.is_empty() {
            esc(text)
        } else {
            format!(r#"<a href="{href}">{}</a>"#, esc(text))
        };
        let _ = write!(
            body,
            "<tr><td><time datetime=\"{0}\">{0}</time></td><td>{1}</td><td>{text}</td></tr>",
            esc(date),
            esc(loc)
        );
    }
    let _ = write!(
        body,
        r#"</tbody></table></div></section><section class="fp-card fp-progress" aria-labelledby="prog-title"><header class="fp-head"><h2 id="prog-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 20V10M10 20V4M16 20v-7M22 20H2"/></svg></span>Research progress</h2><p>Counties with cited radio research, out of every US county equivalent.</p></header>
<p class="big-num"><strong>{}</strong> <span>of {} counties</span></p>{}
<dl class="fp-legend"><div><dt><span class="sw sw-done"></span>Assessed</dt><dd>{}</dd></div><div><dt><span class="sw sw-prog"></span>In progress</dt><dd>{}</dd></div><div><dt><span class="sw sw-none"></span>Not started</dt><dd>{}</dd></div></dl>
<p class="fp-note">Live listening is not offered yet: no audio feed has passed the provider eligibility review.</p><p class="fp-more"><a href="/coverage/">Open the coverage explorer →</a></p></section></div>"#,
        num(started),
        num(all.counties),
        progress(all.assessed, all.in_progress, all.counties),
        num(all.assessed),
        num(all.in_progress),
        num(all.counties - started),
    );

    // Tools
    body.push_str(r#"<div class="fp-row fp-row-3">
<section class="fp-card" aria-labelledby="exp-title"><header class="fp-head"><h2 id="exp-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 3v12m0 0-4.5-4.5M12 15l4.5-4.5M4 17v3h16v-3"/></svg></span>Radio programming &amp; exports</h2><p>Take published data straight into your scanner software.</p></header>
<a class="fp-tool" href="/tools/sdrtrunk/"><strong>SDRTrunk playlist builder</strong><span>Pick sites and talkgroups, preview, and download validated SDRTrunk XML.</span></a>
<a class="fp-tool" href="/tools/sdrtrunk/check/"><strong>Playlist checker</strong><span>Validate an SDRTrunk XML file or compare two in your browser; nothing is uploaded.</span></a></section>
<section class="fp-card" aria-labelledby="api-title"><header class="fp-head"><h2 id="api-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="m8 7-5 5 5 5M16 7l5 5-5 5M13.5 5l-3 14"/></svg></span>Open API</h2><p>JSON with source attribution on every record. No key, no sign-up.</p></header>
<ul class="fp-list"><li><code>/api/v1/coverage</code> county research status</li><li><code>/api/v1/systems</code> systems, sites and talkgroups</li><li><code>/api/v1/licenses</code> by county, callsign or MHz</li><li><code>/api/v1/frequencies</code> and <code>/talkgroups</code></li><li><code>/api/v1/openapi.json</code> full specification</li></ul>
<p class="fp-more"><a href="/api/docs/">API documentation →</a></p></section>
<section class="fp-card" aria-labelledby="con-title"><header class="fp-head"><h2 id="con-title"><span class="fp-ico"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="9" cy="8" r="3.5"/><path d="M2.5 20c.6-3.6 3.2-5.5 6.5-5.5s5.9 1.9 6.5 5.5M16 4.8a3.5 3.5 0 0 1 0 6.4M18 14.8c2 .7 3.2 2.4 3.6 5.2"/></svg></span>Contribute</h2><p>Corrections need a source anyone can check. Scanner-hobby databases are not accepted as sources.</p></header>
<ul class="fp-list fp-ticks"><li>Report a wrong or missing record from its page</li><li>Cite an official publication or public record</li><li>Review the source policy before submitting</li></ul>"#);
    let _ = write!(
        body,
        r#"<p class="fp-cta"><a class="btn" href="{REPO_URL}/issues/new?template=data-correction.yml" rel="nofollow">Submit a correction</a> <a href="/about/sources/">Source policy</a></p></section></div>"#
    );

    render(&st, Page {
        title: HOME_TITLE.into(),
        desc: "Free, source-cited directory of public radio systems, FCC licenses, frequencies and talkgroups. Explore county research, an open API and SDRTrunk tools.".into(),
        path: "/".into(), crumbs: vec![home_crumb()], index: true, body, ld: vec![], modified: None,
    })
}

/// Research tier of a region for map shading: share of its counties researched or in progress.
fn tier(st: &Store, code: &str) -> (&'static str, Stats) {
    let s = stats(st, Some(code));
    let pct = ((s.assessed + s.in_progress) * 100)
        .checked_div(s.counties)
        .unwrap_or(0);
    let t = match pct {
        0 => "t0",
        1..=49 => "t1",
        50..=99 => "t2",
        _ => "t3",
    };
    (t, s)
}

/// Geographic US state map (Census outlines; Alaska, Hawaii and Puerto Rico inset), shaded by
/// county research progress. Regions without an outline (small territories) follow as links.
fn us_geo_map(st: &Store, m: &crate::geo::UsMap) -> String {
    let Some(us) = st.countries.iter().find(|c| c.code == "US") else {
        return String::new();
    };
    let mut out = format!(
        r#"<svg class="fp-map geo-map" viewBox="{}" role="group" aria-label="Map of US states, shaded by county research progress">"#,
        esc(&m.view_box)
    );
    let mut labels = String::new();
    for r in &us.regions {
        let code = r.code.trim_start_matches("US-");
        let Some(shape) = m.states.get(code) else {
            continue;
        };
        let (t, s) = tier(st, &r.code);
        let _ = write!(
            out,
            r#"<a class="{t}" href="{}" aria-label="{}: {} of {} counties researched or in progress"><path d="{}"/><title>{}: {} of {} counties researched or in progress</title></a>"#,
            Store::region_path(us, r),
            esc(&r.name),
            s.assessed + s.in_progress,
            s.counties,
            shape.d,
            esc(&r.name),
            s.assessed + s.in_progress,
            s.counties,
        );
        if let Some([x, y]) = shape.label {
            let _ = write!(
                labels,
                r#"<text class="{t}" x="{x}" y="{}">{code}</text>"#,
                y + 4.0
            );
        }
    }
    let _ = write!(
        out,
        r#"<g class="map-labels" aria-hidden="true">{labels}</g></svg>"#
    );
    let rest: Vec<String> = us
        .regions
        .iter()
        .filter(|r| !m.states.contains_key(r.code.trim_start_matches("US-")))
        .map(|r| {
            format!(
                r#"<a class="{}" href="{}">{}</a>"#,
                tier(st, &r.code).0,
                Store::region_path(us, r),
                esc(&r.name)
            )
        })
        .collect();
    if !rest.is_empty() {
        let _ = write!(
            out,
            r#"<p class="map-extra"><span>Also:</span>{}</p>"#,
            rest.join("")
        );
    }
    out + r#"<p class="fp-map-key"><span class="sw t0"></span>Not started <span class="sw t1"></span>Under 50% <span class="sw t2"></span>50–99% <span class="sw t3"></span>All counties started</p>"#
}

/// County outlines of one state shaded by assessment status, each linked to its county page.
/// `focus` highlights one county (locator map on county pages).
fn county_map(st: &Store, m: &crate::geo::StateMap, focus: Option<&str>) -> String {
    let mut out = format!(
        r#"<svg class="geo-map county-map" viewBox="{}" role="group" aria-label="{}">"#,
        esc(&m.view_box),
        if focus.is_some() {
            "Locator map"
        } else {
            "Map of counties, shaded by research status"
        }
    );
    let mut top = String::new();
    let by_fips: std::collections::HashMap<&str, &County> =
        st.counties.iter().map(|k| (k.fips.as_str(), k)).collect();
    for (fips, d) in &m.counties {
        let Some(k) = by_fips.get(fips.as_str()) else {
            let _ = write!(out, r#"<path class="c-none" d="{d}"/>"#);
            continue;
        };
        let (class, label) = match k.assessment.status {
            AssessmentStatus::Assessed => ("c-done", "assessed"),
            AssessmentStatus::InProgress => ("c-prog", "research in progress"),
            _ => ("c-none", "not started"),
        };
        let here = focus == Some(fips.as_str());
        let link = format!(
            r#"<a class="{}" href="{}" aria-label="{}: {label}"><path d="{d}"/><title>{}: {label}</title></a>"#,
            if here { "c-focus" } else { class },
            st.county_path(k),
            esc(&k.display_name()),
            esc(&k.display_name()),
        );
        // The focused county is drawn last so its outline is not covered by neighbours.
        if here {
            top = link
        } else {
            out.push_str(&link)
        }
    }
    out + &top + "</svg>"
}

/// US tile-grid map (one square per state), shaded by county research progress.
fn us_tile_map(st: &Store) -> String {
    const GRID: &[(&str, u8, u8)] = &[
        ("AK", 0, 0),
        ("ME", 11, 0),
        ("VT", 10, 1),
        ("NH", 11, 1),
        ("WA", 1, 2),
        ("ID", 2, 2),
        ("MT", 3, 2),
        ("ND", 4, 2),
        ("MN", 5, 2),
        ("IL", 6, 2),
        ("WI", 7, 2),
        ("MI", 8, 2),
        ("NY", 9, 2),
        ("RI", 10, 2),
        ("MA", 11, 2),
        ("OR", 1, 3),
        ("NV", 2, 3),
        ("WY", 3, 3),
        ("SD", 4, 3),
        ("IA", 5, 3),
        ("IN", 6, 3),
        ("OH", 7, 3),
        ("PA", 8, 3),
        ("NJ", 9, 3),
        ("CT", 10, 3),
        ("CA", 1, 4),
        ("UT", 2, 4),
        ("CO", 3, 4),
        ("NE", 4, 4),
        ("MO", 5, 4),
        ("KY", 6, 4),
        ("WV", 7, 4),
        ("VA", 8, 4),
        ("MD", 9, 4),
        ("DE", 10, 4),
        ("AZ", 2, 5),
        ("NM", 3, 5),
        ("KS", 4, 5),
        ("AR", 5, 5),
        ("TN", 6, 5),
        ("NC", 7, 5),
        ("SC", 8, 5),
        ("DC", 9, 5),
        ("OK", 4, 6),
        ("LA", 5, 6),
        ("MS", 6, 6),
        ("AL", 7, 6),
        ("GA", 8, 6),
        ("HI", 0, 7),
        ("TX", 4, 7),
        ("FL", 9, 7),
        ("PR", 8, 8),
        ("VI", 9, 8),
        ("GU", 0, 8),
        ("MP", 1, 8),
        ("AS", 2, 8),
    ];
    let Some(us) = st.countries.iter().find(|c| c.code == "US") else {
        return String::new();
    };
    let (w, gap) = (46u32, 4u32);
    let mut out = format!(
        r#"<svg class="fp-map" viewBox="0 0 {} {}" role="group" aria-label="Map of US states and territories">"#,
        12 * (w + gap),
        9 * (w + gap)
    );
    for (code, x, y) in GRID {
        let Some(r) = us.regions.iter().find(|r| r.code == format!("US-{code}")) else {
            continue;
        };
        let (tier, s) = tier(st, &r.code);
        let (px, py) = (u32::from(*x) * (w + gap), u32::from(*y) * (w + gap));
        let _ = write!(
            out,
            r#"<a class="{tier}" href="{}" aria-label="{}: {} of {} counties researched or in progress"><rect x="{px}" y="{py}" width="{w}" height="{w}" rx="6"/><text x="{}" y="{}">{code}</text></a>"#,
            Store::region_path(us, r),
            esc(&r.name),
            s.assessed + s.in_progress,
            s.counties,
            px + w / 2,
            py + w / 2 + 5
        );
    }
    out.push_str("</svg>");
    out + r#"<p class="fp-map-key"><span class="sw t0"></span>Not started <span class="sw t1"></span>Under 50% <span class="sw t2"></span>50–99% <span class="sw t3"></span>All counties started</p>"#
}

/// Thousands separators for display counts.
fn num(n: usize) -> String {
    let d = n.to_string();
    let mut out = String::new();
    for (i, ch) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// Two-part bar: assessed, then in progress, out of the total. SVG keeps it within the CSP (no inline styles).
fn progress(done: usize, prog: usize, total: usize) -> String {
    let w = |n: usize| (n * 1000).checked_div(total).unwrap_or(0);
    format!(
        r#"<svg class="progress" viewBox="0 0 1000 10" preserveAspectRatio="none" role="img" aria-label="{done} assessed and {prog} in progress of {total} counties"><rect class="p-bg" width="1000" height="10"/><rect class="p-done" width="{}" height="10"/><rect class="p-prog" x="{}" width="{}" height="10"/></svg>"#,
        w(done),
        w(done),
        w(prog)
    )
}

/// Region rows: link, kind, assessment meter, systems, talkgroups.
fn region_table(st: &Store, c: &Country) -> String {
    let mut out = String::from(
        r#"<table><thead><tr><th scope="col">Region</th><th scope="col">Type</th><th scope="col">County assessments</th><th scope="col">Systems</th><th scope="col">Talkgroups</th><th scope="col">FCC licences</th></tr></thead><tbody>"#,
    );
    for r in &c.regions {
        let s = stats(st, Some(&r.code));
        let _ = write!(
            out,
            r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}<span class="meta">{} assessed · {} in progress of {}</span></td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            Store::region_path(c, r),
            esc(&r.name),
            esc(&r.kind),
            progress(s.assessed, s.in_progress, s.counties),
            s.assessed,
            s.in_progress,
            s.counties,
            s.systems,
            s.talkgroups,
            s.licenses
        );
    }
    out + "</tbody></table>"
}

async fn countries(State(st): State<AppState>) -> Html<String> {
    let mut body = format!(
        r#"<p class="lede">The directory opens one region at a time, and every county in a region is tracked from the day it opens. {} region(s) in {} country(ies) are open.</p>"#,
        st.countries.iter().map(|c| c.regions.len()).sum::<usize>(),
        st.countries.len()
    );
    for c in &st.countries {
        let _ = write!(
            body,
            r#"<h2><a href="{}">{}</a></h2>{}"#,
            Store::country_path(c),
            esc(&c.name),
            region_table(&st, c)
        );
    }
    render(&st, Page { title: "Countries".into(), desc: "Browse the Open-Radio Network directory by country, with county assessment progress for each region.".into(),
        path: "/countries/".into(), crumbs: vec![home_crumb(), ("Countries".into(), "/countries/".into())], index: true, body, ld: vec![], modified: None })
}

async fn country(State(st): State<AppState>, Path(slug): Path<String>) -> Response {
    let Some(c) = st.countries.iter().find(|c| c.slug == slug) else {
        return missing();
    };
    let body = format!(
        r#"<p class="lede">{} region(s) of {} are open in the directory. Each lists every county it contains and the assessment status of each one.</p>{}"#,
        c.regions.len(),
        esc(&c.name),
        region_table(&st, c)
    );
    let path = Store::country_path(c);
    render(&st, Page { title: format!("Radio systems in {}", c.name),
        desc: format!("Radio reference data for {} by region, with county assessment progress, sources and verification status.", c.name),
        path: path.clone(), crumbs: vec![home_crumb(), ("Countries".into(), "/countries/".into()), (c.name.clone(), path)], index: true, body,
        ld: vec![json!({"@type": "Country", "name": c.name, "identifier": c.code})], modified: None }).into_response()
}

fn systems_table(st: &Store, systems: &[&RadioSystem], region_col: bool) -> String {
    let mut b = String::from(r#"<table><thead><tr><th scope="col">System</th>"#);
    if region_col {
        b.push_str(r#"<th scope="col">Region</th>"#);
    }
    b.push_str(r#"<th scope="col">Operator</th><th scope="col">Scope</th><th scope="col">Protocol</th><th scope="col">Sites</th><th scope="col">Talkgroups</th><th scope="col">Verification</th></tr></thead><tbody>"#);
    for s in systems {
        let _ = write!(
            b,
            r#"<tr><td><a href="{}">{}</a></td>"#,
            Store::system_path(s),
            esc(&s.name)
        );
        if region_col {
            let r = st
                .region(&s.region)
                .map(|(_, r)| r.name.as_str())
                .unwrap_or(&s.region);
            let _ = write!(b, "<td>{}</td>", esc(r));
        }
        let _ = write!(
            b,
            "<td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            esc(s.operator.as_deref().unwrap_or("—")),
            esc(&s.scope),
            s.protocol.label(),
            s.sites.len(),
            s.talkgroups.len(),
            badge(s.verification)
        );
    }
    b + "</tbody></table>"
}

async fn region(State(st): State<AppState>, Path((cs, rs)): Path<(String, String)>) -> Response {
    let Some((c, r)) = find_region(&st, &cs, &rs) else {
        return missing();
    };
    let s = stats(&st, Some(&r.code));
    let counties: Vec<&County> = st.counties.iter().filter(|k| k.region == r.code).collect();
    let systems: Vec<&RadioSystem> = st.systems.iter().filter(|s| s.region == r.code).collect();
    let mut body = listen::fav_button(&Store::region_path(c, r), &r.name);
    let _ = write!(
        body,
        r#"<p class="lede">{name} has {n} counties in the Open-Radio Network inventory; {a} have been assessed so far. {ns} radio system record(s) are published for {name}. Unassessed counties are not claimed to have, or lack, any particular system.</p>{}{}<h2>Radio systems in {name}</h2>"#,
        tiles(&[
            (s.counties.to_string(), "Counties"),
            (s.assessed.to_string(), "Assessed"),
            (s.in_progress.to_string(), "In progress"),
            (s.systems.to_string(), "Systems"),
            (s.talkgroups.to_string(), "Talkgroups"),
            (s.frequencies.to_string(), "Licensed frequencies"),
        ]),
        meter(s.assessed, s.counties, "Counties assessed"),
        name = esc(&r.name),
        n = s.counties,
        a = s.assessed,
        ns = s.systems
    );
    if systems.is_empty() {
        body.push_str("<p>No system records have been published for this region yet.</p>")
    } else {
        body.push_str(&systems_table(&st, &systems, false));
    }
    let feeds: Vec<&openradio_types::LiveFeed> =
        st.feeds.iter().filter(|f| f.region == r.code).collect();
    body.push_str(&listen::section(&st, &feeds, &r.name));
    let _ = write!(
        body,
        r#"<h2>County inventory</h2>{}<p><a href="/coverage/?region={}&amp;status=all#counties">Filter this region in the coverage explorer</a></p>{}<div class="scroll"><table id="counties"><thead><tr><th scope="col">County</th><th scope="col">FIPS</th><th scope="col">Assessment</th><th scope="col">Statewide system</th><th scope="col">Independent systems</th><th scope="col">FCC frequencies</th></tr></thead><tbody>"#,
        match st.geo.state_map(&r.code).await {
            Some(m) => format!(
                r#"<figure class="geo-fig">{}<figcaption class="fp-map-key"><span class="sw c-done"></span>Assessed <span class="sw c-prog"></span>In progress <span class="sw c-none"></span>Not started</figcaption></figure>"#,
                county_map(&st, &m, None)
            ),
            None => String::new(),
        },
        enc(&r.code),
        filter_box("counties", "Filter counties by name or FIPS")
    );
    for k in &counties {
        let _ = write!(
            body,
            r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            st.county_path(k),
            esc(&k.display_name()),
            k.fips,
            badge(k.assessment.status),
            badge(k.assessment.statewide_system_presence),
            badge(k.assessment.independent_systems),
            st.lic
                .county_summary(&k.region, &k.slug)
                .map_or(0, |l| l.frequencies)
        );
    }
    body.push_str(r#"</tbody></table></div><p class="meta">County names and FIPS codes: US Census Bureau. What each status means: <a href="/about/sources/#assessment">county assessment</a>.</p>"#);
    let path = Store::region_path(c, r);
    render(&st, Page { title: format!("{} radio systems and counties", r.name), desc: format!("Radio systems, sites and talkgroups in {} with county-by-county assessment status and the source of every record.", r.name),
        path: path.clone(), crumbs: vec![home_crumb(), (c.name.clone(), Store::country_path(c)), (r.name.clone(), path)], index: true, body,
        ld: vec![json!({"@type": "AdministrativeArea", "name": r.name, "identifier": r.code, "containedInPlace": {"@type": "Country", "name": c.name}})], modified: None }).into_response()
}

#[derive(serde::Deserialize)]
struct LicPage {
    lp: Option<usize>,
}

async fn county(
    State(st): State<AppState>,
    Path((cs, rs, ks)): Path<(String, String, String)>,
    Query(q): Query<LicPage>,
) -> Response {
    let Some((c, r)) = find_region(&st, &cs, &rs) else {
        return missing();
    };
    let peers: Vec<&County> = st.counties.iter().filter(|k| k.region == r.code).collect();
    let Some(i) = peers.iter().position(|k| k.slug == ks) else {
        return missing();
    };
    let (k, a) = (peers[i], &peers[i].assessment);
    let local: Vec<&RadioSystem> = st.systems_in_county(k).collect();
    let statewide: Vec<&RadioSystem> = st
        .systems
        .iter()
        .filter(|s| {
            s.region == r.code && s.scope == "statewide" && !local.iter().any(|l| l.id == s.id)
        })
        .collect();
    let tgs = local
        .iter()
        .flat_map(|s| &s.talkgroups)
        .filter(|t| t.county.as_deref() == Some(k.slug.as_str()))
        .count();
    let name = k.display_name();
    let path = st.county_path(k);
    let lsum = st.lic.county_summary(&k.region, &k.slug).cloned();
    let lp = q.lp.unwrap_or(1);
    if lsum.as_ref().map_or(lp != 1, |s| lp == 0 || lp > s.pages) && q.lp.is_some() {
        return missing();
    }
    let lic = match &lsum {
        Some(_) => st.lic.county(&k.region, &k.slug, lp).await,
        None => None,
    };
    let lic = lic.as_ref();
    let mut body = format!(
        r#"{}<p class="lede">{} is in {}, {} (FIPS {}). Open-Radio Network assessment status: {}.</p><div class="county-top">{}{}</div>"#,
        listen::fav_button(&path, &format!("{name}, {}", r.name)),
        esc(&name),
        esc(&r.name),
        esc(&c.name),
        k.fips,
        badge(a.status),
        facts(&[
            ("FIPS code", k.fips.clone()),
            (
                "County seat",
                k.seat.as_deref().map(esc).unwrap_or_default()
            ),
            ("Statewide system", badge(a.statewide_system_presence)),
            ("Independent systems", badge(a.independent_systems)),
            ("Talkgroups recorded", tgs.to_string()),
            (
                "FCC licences",
                lsum.as_ref().map_or(0, |l| l.licenses).to_string()
            ),
            (
                "Last assessed",
                a.assessed_at
                    .as_deref()
                    .map(esc)
                    .unwrap_or_else(|| "never".into())
            ),
        ]),
        match st.geo.state_map(&r.code).await {
            Some(m) => format!(
                r#"<figure class="geo-fig locator">{}<figcaption>{} within {}</figcaption></figure>"#,
                county_map(&st, &m, Some(&k.fips)),
                esc(&name),
                esc(&r.name)
            ),
            None => String::new(),
        }
    );
    if let Some(n) = &a.notes {
        let _ = write!(body, "<p>{}</p>", esc(n));
    }
    if !a.sources.is_empty() {
        body.push_str(r#"<h2 id="assessment-sources">Assessment sources</h2><ol class="sources">"#);
        for p in &a.sources {
            let name = st
                .registry
                .get(&p.source_id)
                .map_or(p.source_id.as_str(), |s| s.name.as_str());
            let link = p.source_ref.as_deref().map_or(String::new(), |u| {
                format!(r#" <a href="{}" rel="nofollow">{}</a>"#, esc(u), esc(u))
            });
            let _ = write!(
                body,
                "<li>{}.{link} Checked {}.{}</li>",
                esc(name),
                esc(p.verified_at.as_deref().unwrap_or(&p.observed_at)),
                p.notes
                    .as_deref()
                    .map_or(String::new(), |n| format!(" {}", esc(n)))
            );
        }
        body.push_str("</ol>");
    }
    body.push_str("<h2>Radio systems</h2>");
    if local.is_empty() && statewide.is_empty() {
        let _ = write!(
            body,
            "<p>No system records exist for {} yet.</p>",
            esc(&r.name)
        );
    }
    if !local.is_empty() {
        let _ = write!(
            body,
            "<p>Systems with records tied to {}:</p>{}",
            esc(&name),
            systems_table(&st, &local, false)
        );
    }
    if !statewide.is_empty() {
        let _ = write!(
            body,
            r#"<p>Statewide systems in {}. Whether each one serves {} stays <strong>{}</strong> until the county is assessed from a cited source:</p><ul>"#,
            esc(&r.name),
            esc(&name),
            label(a.statewide_system_presence)
        );
        for s in &statewide {
            let _ = write!(
                body,
                r#"<li><a href="{}">{}</a> {}</li>"#,
                Store::system_path(s),
                esc(&s.name),
                badge(s.verification)
            );
        }
        body.push_str("</ul>");
    }
    let feeds: Vec<&openradio_types::LiveFeed> = st
        .feeds
        .iter()
        .filter(|f| f.region == k.region && f.counties.contains(&k.slug))
        .collect();
    body.push_str(&listen::section(&st, &feeds, &name));
    if let (Some(l), Some(sm)) = (lic, &lsum) {
        body.push_str(&license_section(l, &name, sm, lp, &path));
        let n = match crate::exports::county_licences(&st, k).await {
            Some(all) => crate::exports::conventional_channels(&all).len(),
            None => 0,
        };
        if n > 0 {
            let base = format!(
                "/api/v1/exports/counties/{}/{}",
                k.region.to_lowercase(),
                k.slug
            );
            let _ = write!(
                body,
                r#"<h2 id="program">Program a scanner</h2><p>{n} analog FM base and repeater frequencies are licensed in {}, one channel per frequency, from the FCC records above (trunked licences excluded). FCC records carry no CTCSS tones, so none are set. In the SDRTrunk playlist every channel starts switched off, so you choose what to monitor.</p><p class="directory-actions"><a class="btn" href="{base}/sdrtrunk.xml" rel="nofollow">SDRTrunk playlist (XML)</a><a class="btn ghost" href="{base}/trunk-recorder.csv" rel="nofollow">Trunk Recorder channel file (CSV)</a></p><p class="meta">For Trunk Recorder, set a system with <code>"type": "conventional"</code>, <code>"channelFile"</code> naming this file, and a <code>"squelch"</code> suited to your receiver.</p>"#,
                esc(&name)
            );
        }
    }
    let mut needs = Vec::new();
    if a.status != AssessmentStatus::Assessed {
        needs.push(format!("A county assessment citing official publications or FCC licence records (currently {}).", label(a.status)));
    }
    if a.statewide_system_presence == Presence::Unknown {
        let names: Vec<&str> = statewide.iter().map(|s| s.name.as_str()).collect();
        let what = if names.is_empty() {
            "a statewide system".to_string()
        } else {
            names.join(", ")
        };
        needs.push(format!(
            "Whether {} serves agencies in {}.",
            esc(&what),
            esc(&name)
        ));
    }
    if a.independent_systems == Presence::Unknown {
        needs.push(match lic {
            Some(_) => format!("Which of the {} FCC licences below are in active use, and whether any form a trunked or conventional system run by agencies in {}.", lsum.as_ref().map_or(0, |l| l.licenses), esc(&name)),
            None => format!("Whether county or municipal agencies in {} run their own radio systems or conventional channels.", esc(&name)),
        });
    }
    if local.is_empty() {
        needs.push(
            "Sites and talkgroups used by agencies in the county, each with a citation.".into(),
        );
    }
    if !needs.is_empty() {
        body.push_str(r#"<h2>What this record still needs</h2><ul class="todo">"#);
        for n in &needs {
            let _ = write!(body, "<li>{n}</li>");
        }
        let _ = write!(
            body,
            r#"</ul><p>{} <span class="meta">Cite an official document, an FCC licence record or your own observation. Data copied from subscription directories cannot be accepted.</span></p>"#,
            contribute(
                &st,
                &path,
                &name,
                &format!("Contribute a source for {name}")
            )
        );
    }
    let _ = write!(
        body,
        r#"<p><a href="/coverage/compare/?left={}">Compare {}</a></p>"#,
        enc(&format!("{}/{}", k.region, k.slug)),
        esc(&name)
    );
    body.push_str(r#"<nav class="pager" aria-label="Other counties in the region">"#);
    if let Some(p) = i.checked_sub(1).map(|j| peers[j]) {
        let _ = write!(
            body,
            r#"<a href="{}">← {}</a>"#,
            st.county_path(p),
            esc(&p.display_name())
        );
    }
    let _ = write!(
        body,
        r#"<a href="{}">All {} counties</a>"#,
        Store::region_path(c, r),
        peers.len()
    );
    if let Some(n) = peers.get(i + 1) {
        let _ = write!(
            body,
            r#"<a href="{}">{} →</a>"#,
            st.county_path(n),
            esc(&n.display_name())
        );
    }
    let _ = write!(
        body,
        r#"</nav><p class="meta">Machine-readable: <a href="/api/v1/talkgroups?region={0}&amp;county={1}">talkgroups (JSON)</a> · <a href="/api/v1/regions/{0}/children">all {2} counties (JSON)</a></p>"#,
        r.code,
        k.fips,
        esc(&r.name)
    );
    render(&st, Page { title: format!("{name}, {} radio", r.name), desc: format!("Radio systems and talkgroups recorded for {name}, {}, with assessment status, sources and verification status.", r.name),
        path: path.clone(), crumbs: vec![home_crumb(), (c.name.clone(), Store::country_path(c)), (r.name.clone(), Store::region_path(c, r)), (name.clone(), path)],
        // Extra licence pages (?lp=N) repeat the county page, so only the plain URL is indexed.
        index: st.county_indexable(k) && q.lp.is_none(), body, modified: a.assessed_at.clone(),
        ld: vec![json!({"@type": "AdministrativeArea", "name": name, "identifier": k.fips, "containedInPlace": {"@type": "AdministrativeArea", "name": r.name}})] }).into_response()
}

async fn systems(State(st): State<AppState>) -> Html<String> {
    let all = stats(&st, None);
    let list: Vec<&RadioSystem> = st.systems.iter().collect();
    let official = list
        .iter()
        .filter(|s| label(s.verification) == "official source")
        .count();
    let body = format!(
        r#"<p class="lede">{} system record(s) with {} site(s) and {} talkgroup(s); {} confirmed from an official source. Each record lists where its data came from.</p>{}"#,
        all.systems,
        all.sites,
        all.talkgroups,
        official,
        systems_table(&st, &list, true)
    );
    render(&st, Page { title: "Radio systems".into(), desc: "Index of public radio systems in the Open-Radio Network directory, with operator, protocol, sites, talkgroups and verification status.".into(),
        path: "/systems/".into(), crumbs: vec![home_crumb(), ("Systems".into(), "/systems/".into())], index: true, body, ld: vec![], modified: None })
}

async fn system(State(st): State<AppState>, Path(slug): Path<String>) -> Response {
    let Some(s) = st.systems.iter().find(|s| s.slug == slug) else {
        return missing();
    };
    let Some((c, r)) = st.region(&s.region) else {
        return missing();
    };
    let modified = last_modified(&s.provenance).map(String::from);
    let operator = s
        .operator
        .as_deref()
        .unwrap_or("an operator not yet recorded");
    let path = Store::system_path(s);
    let cc = s
        .sites
        .iter()
        .filter(|x| !x.control_channels.is_empty())
        .count();
    // Answer-first summary built only from stored facts.
    let mut body = format!(
        r#"<p class="lede">{name} is a {scope} {proto} radio system in {region}, operated by {op}. Open-Radio Network documents {ns} site(s) and {nt} talkgroup(s) for it. Verification status: {v}. Last updated: {m}. {live}</p>"#,
        name = esc(&s.name),
        scope = esc(&s.scope),
        proto = s.protocol.label(),
        region = esc(&r.name),
        op = esc(operator),
        ns = s.sites.len(),
        nt = s.talkgroups.len(),
        v = badge(s.verification),
        m = modified.as_deref().unwrap_or("unknown"),
        live = match st
            .feeds
            .iter()
            .filter(|f| f.systems.contains(&s.slug))
            .count()
        {
            0 => "Live feeds: none authorized yet.".to_string(),
            n => format!("Live feeds: {n} reviewed."),
        }
    );
    body.insert_str(0, &listen::fav_button(&path, &s.name));
    if let Some(d) = &s.description {
        let _ = write!(body, "<p>{}</p>", esc(d));
    }
    let counties: Vec<String> = s
        .counties
        .iter()
        .filter_map(|k| st.county(&s.region, k))
        .map(|k| format!(r#"<a href="{}">{}</a>"#, st.county_path(k), esc(&k.name)))
        .collect();
    body.push_str(&facts(&[
        (
            "Operator",
            esc(s.operator.as_deref().unwrap_or("not recorded")),
        ),
        ("Scope", esc(&s.scope)),
        ("Protocol", s.protocol.label().into()),
        (
            "Region",
            format!(
                r#"<a href="{}">{}</a>"#,
                Store::region_path(c, r),
                esc(&r.name)
            ),
        ),
        (
            "Counties linked",
            if counties.is_empty() {
                "none recorded".into()
            } else {
                counties.join(", ")
            },
        ),
        ("Sources", s.provenance.len().to_string()),
    ]));
    let checks = [
        (s.operator.is_some(), "Operator named".to_string()),
        (
            s.provenance.iter().any(|p| p.source_ref.is_some()),
            "Source document linked".to_string(),
        ),
        (cc > 0, format!("Sites with control channels ({cc})")),
        (
            !s.talkgroups.is_empty(),
            format!("Talkgroups ({})", s.talkgroups.len()),
        ),
        (cc > 0, "SDRTrunk export available".to_string()),
    ];
    body.push_str(r#"<h2>Record completeness</h2><ul class="checks">"#);
    for (ok, t) in &checks {
        let _ = write!(
            body,
            r#"<li class="{}">{t}</li>"#,
            if *ok { "yes" } else { "no" }
        );
    }
    body.push_str("</ul>");
    let _ = write!(body, "<h2>Sites ({})</h2>", s.sites.len());
    if s.sites.is_empty() {
        body.push_str("<p>No sites have been verified and published yet.</p>")
    } else {
        let list = |v: &[openradio_types::Frequency]| {
            v.iter()
                .map(|f| f.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        body.push_str(r#"<table><thead><tr><th scope="col">Site</th><th scope="col">County</th><th scope="col">Control channels (MHz)</th><th scope="col">Other frequencies (MHz)</th><th scope="col">Status</th></tr></thead><tbody>"#);
        for x in &s.sites {
            let county = x
                .county
                .as_deref()
                .and_then(|k| st.county(&s.region, k))
                .map(|k| format!(r#"<a href="{}">{}</a>"#, st.county_path(k), esc(&k.name)))
                .unwrap_or_else(|| "—".into());
            let _ = write!(
                body,
                "<tr><td>{}</td><td>{county}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&x.name),
                list(&x.control_channels),
                list(&x.frequencies),
                badge(x.verification)
            );
        }
        body.push_str("</tbody></table>");
    }
    if !s.license_holders.is_empty() {
        let rows = st.lic.trunked(&s.region).await;
        let by: Vec<&crate::licenses::TrunkedRow> = rows
            .iter()
            .filter(|r| s.license_holders.contains(&r.licensee))
            .collect();
        if !by.is_empty() {
            let nf: std::collections::BTreeSet<&str> = by
                .iter()
                .flat_map(|r| r.mhz.iter().map(String::as_str))
                .collect();
            let _ = write!(
                body,
                r#"<h2 id="licences">Related FCC trunked licences ({n})</h2><p>Trunked public-safety licences that the FCC Universal Licensing System lists for {who}: {n} callsign(s) covering {nf} distinct frequencies. The FCC record names the licensee, not the network, so these are shown as related authorisations, not as confirmed {name} sites or control channels.</p>{filter}<div class="scroll"><table id="rel"><thead><tr><th scope="col">Callsign</th><th scope="col">Service</th><th scope="col">Counties</th><th scope="col">Site cities</th><th scope="col">Frequencies</th></tr></thead><tbody>"#,
                n = by.len(),
                nf = nf.len(),
                who = s
                    .license_holders
                    .iter()
                    .map(|h| esc(h))
                    .collect::<Vec<_>>()
                    .join(" / "),
                name = esc(&s.name),
                filter = filter_box("rel", "Filter by callsign, county, city or frequency")
            );
            for r in &by {
                let counties: Vec<String> = r
                    .counties
                    .iter()
                    .filter_map(|c| st.county(&s.region, c))
                    .map(|k| {
                        format!(
                            r#"<a href="{}#licences">{}</a>"#,
                            st.county_path(k),
                            esc(&k.name)
                        )
                    })
                    .collect();
                let mut mhz: Vec<&str> = r.mhz.iter().map(String::as_str).collect();
                mhz.sort_by(|a, b| {
                    a.parse::<f64>()
                        .unwrap_or(0.0)
                        .total_cmp(&b.parse().unwrap_or(0.0))
                });
                let _ = write!(
                    body,
                    "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                    lic_link(&r.callsign),
                    service(&r.service),
                    counties.join(", "),
                    esc(&r.cities.join(", ")),
                    mhz.join(", ")
                );
            }
            body.push_str("</tbody></table></div>");
        }
    }
    let _ = write!(body, "<h2>Talkgroups ({})</h2>", s.talkgroups.len());
    if s.talkgroups.is_empty() {
        body.push_str("<p>No talkgroups have been verified and published yet.</p>")
    } else {
        body.push_str(&filter_box("tgs", "Filter by ID, tag, agency or category"));
        body.push_str(r#"<div class="scroll"><table id="tgs"><thead><tr><th scope="col">DEC</th><th scope="col">HEX</th><th scope="col">Alpha tag</th><th scope="col">Description</th><th scope="col">Agency</th><th scope="col">Category</th><th scope="col">Status</th></tr></thead><tbody>"#);
        for t in &s.talkgroups {
            let _ = write!(
                body,
                "<tr><td>{0}</td><td>{0:X}</td><td>{1}</td><td>{2}</td><td>{3}</td><td>{4}</td><td>{5}{6}</td></tr>",
                t.id.get(),
                esc(&t.alpha_tag),
                esc(t.description.as_deref().unwrap_or("")),
                esc(t.agency.as_deref().unwrap_or("")),
                esc(t.category.as_deref().unwrap_or("")),
                badge(t.verification),
                if t.encrypted {
                    r#" <span class="badge neutral">encrypted</span>"#
                } else {
                    ""
                }
            );
        }
        body.push_str("</tbody></table></div>");
    }
    body.push_str(r#"<h2>Sources</h2><table><thead><tr><th scope="col">Source</th><th scope="col">Observed</th><th scope="col">Confidence</th><th scope="col">Notes</th></tr></thead><tbody>"#);
    for p in &s.provenance {
        let src = st.registry.get(&p.source_id);
        let _ = write!(
            body,
            "<tr><td>{}{}</td><td>{}</td><td>{}%</td><td>{}</td></tr>",
            esc(src.map(|x| x.name.as_str()).unwrap_or(&p.source_id)),
            p.source_ref
                .as_deref()
                .map(|u| format!(r#"<br><a href="{0}" rel="nofollow">{0}</a>"#, esc(u)))
                .unwrap_or_default(),
            esc(&p.observed_at),
            p.confidence,
            esc(p.notes.as_deref().unwrap_or(""))
        );
    }
    let xml = if cc > 0 {
        format!(
            r#"<a href="/api/v1/systems/{}/sdrtrunk.xml" rel="nofollow">SDRTrunk playlist (XML)</a>"#,
            s.slug
        )
    } else {
        "SDRTrunk playlist: available once a site has a verified control channel".into()
    };
    let tr = match (cc > 0, s.talkgroups.is_empty()) {
        (true, false) => format!(
            r#"Trunk Recorder: <a href="/api/v1/systems/{0}/trunk-recorder.json" rel="nofollow">system entry (JSON)</a> and <a href="/api/v1/systems/{0}/trunk-recorder-talkgroups.csv" rel="nofollow">talkgroups file (CSV)</a>"#,
            s.slug
        ),
        (true, true) => format!(
            r#"Trunk Recorder: <a href="/api/v1/systems/{}/trunk-recorder.json" rel="nofollow">system entry (JSON)</a>; talkgroups file once talkgroups are published"#,
            s.slug
        ),
        _ => "Trunk Recorder files: available once a site has a verified control channel".into(),
    };
    let _ = write!(
        body,
        r#"</tbody></table><h2>Download</h2><ul class="dl"><li><a href="/api/v1/systems/{0}">System record (JSON)</a></li><li><a href="/api/v1/systems/{0}/sites">Sites (JSON)</a></li><li><a href="/api/v1/systems/{0}/talkgroups">Talkgroups (JSON)</a></li><li>{xml}</li><li>{tr}</li></ul><p>{1}</p>"#,
        s.slug,
        format_args!(
            r#"<a class="btn" href="{}">Open in SDRTrunk Studio</a> {}"#,
            studio::system_path(s),
            contribute(&st, &path, &s.name, "Report a correction or add a source")
        )
    );
    let url = format!("{}{path}", st.base_url);
    let ld = json!({"@type": "Dataset", "@id": format!("{url}#dataset"), "name": s.name, "description": s.description.clone().unwrap_or_else(|| format!("Radio system record for {}", s.name)),
        "url": url, "identifier": s.id, "creator": {"@id": format!("{}/#publisher", st.base_url)}, "dateModified": modified,
        "spatialCoverage": {"@type": "AdministrativeArea", "name": r.name}, "isAccessibleForFree": true,
        "distribution": [{"@type": "DataDownload", "encodingFormat": "application/json", "contentUrl": format!("{}/api/v1/systems/{}", st.base_url, s.slug)}]});
    let feeds: Vec<&openradio_types::LiveFeed> = st
        .feeds
        .iter()
        .filter(|f| f.systems.contains(&s.slug))
        .collect();
    body.push_str(&listen::section(&st, &feeds, &s.name));
    render(
        &st,
        Page {
            title: s.name.clone(),
            desc: format!(
                "{} ({}): operator, sites, talkgroups, sources and verification status.",
                s.name, r.name
            ),
            path: path.clone(),
            crumbs: vec![
                home_crumb(),
                (c.name.clone(), Store::country_path(c)),
                (r.name.clone(), Store::region_path(c, r)),
                (s.name.clone(), path),
            ],
            index: Store::system_indexable(s),
            body,
            ld: vec![ld],
            modified,
        },
    )
    .into_response()
}

/// Region (state, district or territory) by name or postal code, e.g. `Ohio` or `OH`.
fn region_named<'a>(st: &'a Store, s: &str) -> Option<(&'a Country, &'a Region)> {
    let n = crate::geo::norm(s);
    st.countries.iter().find_map(|c| {
        c.regions
            .iter()
            .find(|r| {
                crate::geo::norm(&r.name) == n
                    || r.code
                        .rsplit('-')
                        .next()
                        .is_some_and(|x| x.eq_ignore_ascii_case(s.trim()))
            })
            .map(|r| (c, r))
    })
}

/// State, ZIP code and city/town results (Census-derived lookups). Returns the number of hits.
async fn place_results(st: &Store, q: &str, body: &mut String) -> usize {
    let mut hits = 0;
    let by_fips = |f: &str| st.counties.iter().find(|k| k.fips == f);
    let county_cell = |f: &str| match by_fips(f) {
        Some(k) => {
            let rn = st
                .region(&k.region)
                .map_or(k.region.as_str(), |(_, r)| r.name.as_str());
            format!(
                r#"<a href="{}">{}</a>, {} {}"#,
                st.county_path(k),
                esc(&k.display_name()),
                esc(rn),
                badge(k.assessment.status)
            )
        }
        None => format!("County {f}"),
    };
    // State by name or postal code
    if let Some((c, r)) = region_named(st, q) {
        hits += 1;
        let s = stats(st, Some(&r.code));
        let _ = write!(
            body,
            r#"<h2>State</h2><div class="cards"><a class="card result-card" href="{}"><h3>{}</h3><p>{} counties · {} researched or in progress · {} radio systems</p></a></div>"#,
            Store::region_path(c, r),
            esc(&r.name),
            num(s.counties),
            num(s.assessed + s.in_progress),
            s.systems
        );
    }
    // ZIP code (ZIP+4 accepted)
    let zip: String = q.trim().chars().take(5).collect();
    let zip_like = q.trim().len() == 5 || (q.trim().len() == 10 && q.trim().as_bytes()[5] == b'-');
    if zip_like && let Some(rows) = st.geo.zip(&zip).await {
        hits += 1;
        let _ = write!(
            body,
            r#"<h2>ZIP code {zip}</h2><p class="meta">Census ZIP Code Tabulation Area {zip}, which approximates the USPS ZIP code. Share is the part of its land area in each county.</p><table><thead><tr><th scope="col">County</th><th scope="col">Share of ZIP area</th></tr></thead><tbody>"#
        );
        for (f, pct) in rows {
            let _ = write!(body, "<tr><td>{}</td><td>{pct}%</td></tr>", county_cell(&f));
        }
        body.push_str("</tbody></table>");
    }
    // City or town, optionally followed by a state: "Columbus, OH", "Columbus Ohio"
    if q.chars().any(|c| c.is_alphabetic()) {
        let (name, state) = match q.rsplit_once(',') {
            Some((a, b)) => (a.trim(), region_named(st, b)),
            None => match q.trim().rsplit_once(' ') {
                Some((a, b)) if region_named(st, b).is_some() && b.len() == 2 => {
                    (a.trim(), region_named(st, b))
                }
                _ => (q.trim(), None),
            },
        };
        let code = state.map(|(_, r)| r.code.trim_start_matches("US-").to_string());
        let places = st.geo.places(name, code.as_deref(), 50).await;
        if !places.is_empty() {
            hits += places.len();
            let _ = write!(
                body,
                r#"<h2>Cities and towns ({})</h2><p class="meta">Census places. A place that spans counties is listed under the county holding its Census internal point.</p><table><thead><tr><th scope="col">Place</th><th scope="col">County</th></tr></thead><tbody>"#,
                places.len()
            );
            for p in places {
                let _ = write!(
                    body,
                    "<tr><td>{}, {}</td><td>{}</td></tr>",
                    esc(&p.name),
                    esc(&p.state),
                    county_cell(&p.fips)
                );
            }
            body.push_str("</tbody></table>");
        }
    }
    hits
}

#[derive(serde::Deserialize)]
struct SearchQuery {
    q: Option<String>,
}

async fn search(State(st): State<AppState>, Query(sq): Query<SearchQuery>) -> Html<String> {
    let q: String = sq.q.unwrap_or_default().trim().chars().take(80).collect();
    let n = q.to_lowercase();
    let has = |s: &str| !n.is_empty() && s.to_lowercase().contains(&n);
    let mut body = SEARCH_FORM.replace("{q}", &esc(&q));
    if !n.is_empty() {
        let mut hits = place_results(&st, &q, &mut body).await;
        let ks: Vec<&County> = st
            .counties
            .iter()
            .filter(|k| has(&k.name) || has(&k.display_name()) || k.fips == q)
            .take(50)
            .collect();
        if !ks.is_empty() {
            hits += ks.len();
            let _ = write!(
                body,
                r#"<h2>Counties ({})</h2><table><thead><tr><th scope="col">County</th><th scope="col">Region</th><th scope="col">FIPS</th><th scope="col">Assessment</th></tr></thead><tbody>"#,
                ks.len()
            );
            for k in ks {
                let rn = st
                    .region(&k.region)
                    .map(|(_, r)| r.name.as_str())
                    .unwrap_or(&k.region);
                let _ = write!(
                    body,
                    r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                    st.county_path(k),
                    esc(&k.display_name()),
                    esc(rn),
                    k.fips,
                    badge(k.assessment.status)
                );
            }
            body.push_str("</tbody></table>");
        }
        let ss: Vec<&RadioSystem> = st
            .systems
            .iter()
            .filter(|s| has(&s.name) || has(&s.slug) || s.operator.as_deref().is_some_and(has))
            .collect();
        if !ss.is_empty() {
            hits += ss.len();
            let _ = write!(
                body,
                "<h2>Systems ({})</h2>{}",
                ss.len(),
                systems_table(&st, &ss, true)
            );
        }
        let id: Option<u32> = n
            .strip_prefix("0x")
            .map_or_else(|| n.parse().ok(), |id| u32::from_str_radix(id, 16).ok());
        let tgs: Vec<(&RadioSystem, &openradio_types::Talkgroup)> = st
            .systems
            .iter()
            .flat_map(|s| s.talkgroups.iter().map(move |t| (s, t)))
            .filter(|(_, t)| {
                id == Some(t.id.get())
                    || has(&t.alpha_tag)
                    || t.description.as_deref().is_some_and(has)
                    || t.agency.as_deref().is_some_and(has)
            })
            .take(100)
            .collect();
        if !tgs.is_empty() {
            hits += tgs.len();
            let _ = write!(
                body,
                r#"<h2>Talkgroups ({})</h2><table><thead><tr><th scope="col">DEC</th><th scope="col">Alpha tag</th><th scope="col">Description</th><th scope="col">System</th><th scope="col">Status</th></tr></thead><tbody>"#,
                tgs.len()
            );
            for (s, t) in tgs {
                let _ = write!(
                    body,
                    r#"<tr><td>{}</td><td>{}</td><td>{}</td><td><a href="{}">{}</a></td><td>{}</td></tr>"#,
                    t.id.get(),
                    esc(&t.alpha_tag),
                    esc(t.description.as_deref().unwrap_or("")),
                    Store::system_path(s),
                    esc(&s.name),
                    badge(t.verification)
                );
            }
            body.push_str("</tbody></table>");
        }
        if let Some(frequency) = search_frequency(&n) {
            let matches = frequency_matches(&st, frequency);
            if !matches.is_empty() {
                hits += matches.len();
                let _ = write!(
                    body,
                    r#"<h2>Frequencies ({} MHz)</h2><div class="scroll" tabindex="0" role="region" aria-label="Frequency results"><table><thead><tr><th scope="col">Site</th><th scope="col">System</th><th scope="col">Role</th><th scope="col">Verification</th></tr></thead><tbody>"#,
                    frequency
                );
                for (s, site, role) in matches {
                    let _ = write!(
                        body,
                        r#"<tr><th scope="row">{}</th><td><a href="{}">{}</a></td><td>{role}</td><td>{}</td></tr>"#,
                        esc(&site.name),
                        esc(&Store::system_path(s)),
                        esc(&s.name),
                        badge(site.verification)
                    );
                }
                body.push_str("</tbody></table></div>");
            }
        }
        let up = q.to_uppercase();
        let m = crate_mhz(&q);
        // (callsign, licensee, service, county keys, frequencies)
        let mut ls: Vec<(String, String, String, Vec<String>, String)> = Vec::new();
        if let Some((l, keys)) = st.lic.callsign(&up).await {
            let f: std::collections::BTreeSet<&str> =
                l.frequencies.iter().map(|f| f.mhz.as_str()).collect();
            let f = f.into_iter().collect::<Vec<_>>().join(", ");
            ls.push((l.callsign, l.licensee, l.service, keys, f));
        }
        if let Some(m) = &m {
            for h in st.lic.mhz(m).await.into_iter().take(200) {
                ls.push((h.callsign, h.licensee, h.service, vec![h.county], h.mhz));
            }
        }
        if !ls.is_empty() {
            hits += ls.len();
            let _ = write!(
                body,
                r#"<h2>FCC licences ({})</h2><table><thead><tr><th scope="col">Callsign</th><th scope="col">Licensee</th><th scope="col">Service</th><th scope="col">County</th><th scope="col">Frequencies</th></tr></thead><tbody>"#,
                ls.len()
            );
            for (cs, who, svc, keys, f) in &ls {
                let counties: Vec<String> = keys
                    .iter()
                    .filter_map(|k| k.split_once('/'))
                    .filter_map(|(r, c)| st.county(r, c))
                    .map(|k| {
                        format!(
                            r#"<a href="{}#licences">{}</a>"#,
                            st.county_path(k),
                            esc(&k.display_name())
                        )
                    })
                    .collect();
                let _ = write!(
                    body,
                    r#"<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                    lic_link(cs),
                    esc(who),
                    service(svc),
                    counties.join(", "),
                    esc(f)
                );
            }
            body.push_str("</tbody></table>");
        }
        if hits == 0 {
            let _ = write!(
                body,
                "<p>No records match “{}”. ZIP codes match by five digits, cities and towns by name (add a state, as in “Columbus, OH”), states by name or postal code, counties by name or five-digit FIPS code, systems by name or operator, talkgroups by decimal or 0x-prefixed hexadecimal ID, alpha tag, description or agency, frequencies by exact MHz or Hz, and FCC licences by callsign or exact frequency.</p>",
                esc(&q)
            );
        }
    }
    let title = if q.is_empty() {
        "Search".to_string()
    } else {
        format!("Search: {q}")
    };
    render(
        &st,
        Page {
            title,
            desc:
                "Search counties, radio systems, talkgroups and frequencies in the Open-Radio Network directory."
                    .into(),
            path: "/search/".into(),
            crumbs: vec![home_crumb(), ("Search".into(), "/search/".into())],
            index: false,
            body,
            ld: vec![],
            modified: None,
        },
    )
}

fn search_frequency(query: &str) -> Option<Frequency> {
    if let Some(value) = query.strip_suffix("hz").filter(|_| !query.ends_with("mhz")) {
        return Frequency::from_hz(value.trim().parse().ok()?).ok();
    }
    let explicit_mhz = query.strip_suffix("mhz");
    let value = explicit_mhz.unwrap_or(query).trim();
    if explicit_mhz.is_some() && !value.contains('.') && value.len() > 4 {
        return None;
    }
    if value.len() <= 10 && value.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        value.parse().ok()
    } else {
        None
    }
}

fn frequency_matches(
    st: &Store,
    f: Frequency,
) -> Vec<(&RadioSystem, &openradio_types::Site, &'static str)> {
    st.systems
        .iter()
        .flat_map(|s| {
            s.sites.iter().filter_map(move |site| {
                if site.control_channels.contains(&f) {
                    Some((s, site, "Control channel"))
                } else if site.frequencies.contains(&f) {
                    Some((s, site, "Site frequency"))
                } else {
                    None
                }
            })
        })
        .take(100)
        .collect()
}

async fn api_docs(State(st): State<AppState>) -> Html<String> {
    let spec = crate::openapi();
    let base = &st.base_url;
    let mut body = format!(
        r#"<p class="lede">The Open-Radio Network API is free, read-only and needs no key or account. Responses are JSON; list responses include <code>meta.attribution</code> naming every source in the result, and data from sources that do not permit reuse is never returned. Specification: <a href="/api/v1/openapi.json">openapi.json</a> (OpenAPI 3.1).</p>
<h2>Quick start</h2><pre><code>curl '{base}/api/v1/systems?region=US-OH'
curl '{base}/api/v1/coverage?region=US-OH&amp;status=not_assessed&amp;limit=5'
curl '{base}/api/v1/talkgroups?region=US-OH&amp;county=39113'</code></pre>
<p>Lists accept <code>limit</code> (1–1000, default 100) and <code>offset</code>. Geographic filters take an ISO 3166-2 code (<code>region=US-OH</code>, or <code>state=OH</code>) and a county name, slug or FIPS code. CORS is open, so the API can be called from a browser.</p><h2>Endpoints</h2><table><thead><tr><th scope="col">Endpoint</th><th scope="col">Description</th><th scope="col">Filters</th><th scope="col">Example</th></tr></thead><tbody>"#
    );
    for (path, op) in spec["paths"].as_object().unwrap() {
        let params: Vec<String> = op["get"]["parameters"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|p| p["in"] == "query" && p["name"] != "limit" && p["name"] != "offset")
            .map(|p| {
                format!(
                    r#"<code title="{}">{}</code>"#,
                    esc(p["description"].as_str().unwrap_or("")),
                    esc(p["name"].as_str().unwrap_or(""))
                )
            })
            .collect();
        let id = if path.starts_with("/sources") {
            st.registry.sources.keys().next().map_or("", |k| k.as_str())
        } else {
            st.systems.first().map_or("", |s| s.slug.as_str())
        };
        let example = path.replace("{code}", "US-OH").replace("{id}", id);
        // File downloads need a real selection (and may be empty until data exists): no sample link.
        let try_it = if path.ends_with(".xml")
            || path.ends_with(".csv")
            || path.contains("trunk-recorder")
        {
            String::new()
        } else {
            format!(
                r#"<a href="/api/v1{}" rel="nofollow">try it</a>"#,
                esc(&example)
            )
        };
        let _ = write!(
            body,
            "<tr><td><code>GET /api/v1{}</code></td><td>{}</td><td>{}</td><td>{try_it}</td></tr>",
            esc(path),
            esc(op["get"]["summary"].as_str().unwrap_or("")),
            params.join(" ")
        );
    }
    let _ = write!(
        body,
        r#"</tbody></table><h2>Using the data</h2><p>Credit the sources listed in <code>meta.attribution</code> when you republish data. The full policy, including fair-use limits, is in <a href="{REPO_URL}/blob/main/API-POLICY.md">API-POLICY.md</a>.</p>"#
    );
    render(&st, Page { title: "Open-Radio Network API".into(), desc: "Free public API for radio systems, talkgroups and frequencies, with attribution metadata and no key required.".into(), path: "/api/docs/".into(),
        crumbs: vec![home_crumb(), ("API".into(), "/api/docs/".into())], index: true, body,
        ld: vec![json!({"@type": "TechArticle", "headline": "Open-Radio Network API", "author": {"@id": format!("{}/#publisher", st.base_url)}})], modified: None })
}

async fn sources(State(st): State<AppState>) -> Html<String> {
    let cleared = st
        .registry
        .sources
        .values()
        .filter(|s| s.publicly_exposable(&st.today))
        .count();
    let mut body = format!(
        r#"<p class="lede">Every Open-Radio Network record names its source. This registry lists each source, how it is collected and whether its data may be published: {cleared} of {} are cleared today. Sources whose terms do not permit reuse are listed for transparency, but their data is never served.</p><h2>Registry</h2><table><thead><tr><th scope="col">Source</th><th scope="col">Class</th><th scope="col">Collected by</th><th scope="col">License</th><th scope="col">Published</th><th scope="col">Policy review</th></tr></thead><tbody>"#,
        st.registry.sources.len()
    );
    for s in st.registry.sources.values() {
        let public = if s.publicly_exposable(&st.today) {
            r#"<span class="badge ok">yes</span>"#
        } else {
            r#"<span class="badge bad">no</span>"#
        };
        let name = match &s.homepage {
            Some(h) => format!(
                r#"<a href="{}" rel="nofollow">{}</a>"#,
                esc(h),
                esc(&s.name)
            ),
            None => esc(&s.name),
        };
        let _ = write!(
            body,
            "<tr><td>{name}</td><td>{}</td><td>{}</td><td>{}</td><td>{public}</td><td><time datetime=\"{date}\">{date}</time></td></tr>",
            esc(&label(s.class)),
            esc(&label(s.acquisition)),
            esc(s.license.as_deref().unwrap_or("—")),
            date = esc(&s.last_policy_review)
        );
    }
    body.push_str(r#"</tbody></table><p class="meta">Machine-readable: <a href="/api/v1/sources">/api/v1/sources</a>.</p><h2 id="verification">Verification levels</h2><table><thead><tr><th scope="col">Level</th><th scope="col">Meaning</th></tr></thead><tbody>"#);
    for (k, tone, m) in LEVELS {
        let _ = write!(
            body,
            r#"<tr><td><span class="badge {tone}">{}</span></td><td>{m}</td></tr>"#,
            k.replace('_', " ")
        );
    }
    body.push_str(r#"</tbody></table><h2 id="assessment">County assessment</h2><table><thead><tr><th scope="col">Status</th><th scope="col">Meaning</th></tr></thead><tbody>"#);
    for (k, m) in STATUSES {
        let _ = write!(body, "<tr><td>{}</td><td>{m}</td></tr>", badge(k));
    }
    body.push_str("</tbody></table><p>The statewide-system and independent-system columns read <em>unknown</em> until an assessment cites evidence, then <em>present</em>, <em>partial</em> or <em>not present</em>.</p>");
    render(&st, Page { title: "Data sources and licensing".into(), desc: "Where Open-Radio Network data comes from, which sources may be published, and what each verification level means.".into(),
        path: "/about/sources/".into(), crumbs: vec![home_crumb(), ("Sources".into(), "/about/sources/".into())], index: true, body, ld: vec![], modified: None })
}

/// Progressive enhancement for optional directory table filters.
const JS: &str = r##"const FK="openradio-favs",favs=()=>{try{return JSON.parse(localStorage.getItem(FK))||[]}catch(e){return[]}},keep=v=>{try{localStorage.setItem(FK,JSON.stringify(v))}catch(e){}};
document.querySelectorAll("[data-fav]").forEach(b=>{const u=b.dataset.fav,show=()=>{const on=favs().some(f=>f.u===u);b.setAttribute("aria-pressed",on);b.textContent=on?"\u2605 Saved to favorites":"\u2606 Save to favorites"};b.hidden=false;show();b.addEventListener("click",()=>{const v=favs();keep(v.some(f=>f.u===u)?v.filter(f=>f.u!==u):[...v,{u,t:b.dataset.favTitle}]);show()})});
const FL=document.getElementById("favs");if(FL){const none=document.getElementById("favs-empty"),sync=()=>{FL.hidden=!FL.children.length;if(none)none.hidden=!!FL.children.length};favs().forEach(f=>{if(typeof f.u!=="string"||!/^\/[a-z0-9\-\/]*$/.test(f.u))return;const li=document.createElement("li"),a=document.createElement("a"),x=document.createElement("button");a.href=f.u;a.textContent=f.t||f.u;x.type="button";x.className="link-btn";x.textContent="Remove";x.addEventListener("click",()=>{keep(favs().filter(g=>g.u!==f.u));li.remove();sync()});li.append(a," ",x);FL.append(li)});sync()}
document.querySelectorAll("audio[data-player]").forEach(a=>{const s=document.getElementById(a.dataset.player),say=t=>{if(s)s.textContent=t};a.addEventListener("playing",()=>say("Playing live audio from the provider."));a.addEventListener("waiting",()=>say("Buffering\u2026"));a.addEventListener("error",()=>say("The stream did not respond. The provider may be offline."),true)});
document.querySelectorAll("[data-filter]").forEach(i=>{i.hidden=false;const rows=[...document.querySelectorAll("#"+i.dataset.filter+" tbody tr")];i.addEventListener("input",()=>{const q=i.value.trim().toLowerCase();rows.forEach(r=>r.hidden=!!q&&!r.textContent.toLowerCase().includes(q))})});"##;

/// Design tokens: dense, console-style layout; WCAG AA contrast in both schemes.
const CSS: &str = concat!(
    r#":root{color-scheme:light;--navy:#0B1B3D;--navy2:#13295A;--blue:#1F66D9;--blue2:#2F7DF0;--cyan:#22B3E6;--violet:#6A5AE0;--mint:#14A37F;--white:#FFFFFF;
--bg:#EEF2F8;--panel:#FFFFFF;--panel2:#F4F7FC;--fg:#0F1D3A;--muted:#5B6B88;--line:#DCE3EE;--line2:#C9D4E5;--accent:#1F66D9;
--grad:linear-gradient(90deg,#2F7DF0,#22B3E6);
--ok-bg:#E3F6EF;--ok-fg:#0E7A5E;--warn-bg:#FFF4DB;--warn-fg:#9A6400;--bad-bg:#FDE7EA;--bad-fg:#B4233A;--neutral-bg:#EBEFF6;
--shadow:0 1px 2px rgba(15,29,58,.06),0 4px 14px rgba(15,29,58,.05);
--font:"Montserrat",system-ui,-apple-system,"Segoe UI",sans-serif;--display:"Montserrat",system-ui,sans-serif;--mono:ui-monospace,SFMono-Regular,Consolas,monospace;--r:.75rem;--wrap:78rem;--gut:clamp(1rem,3vw,1.75rem)}
*{box-sizing:border-box}
html{scroll-padding-top:5.5rem}
body{margin:0;color:var(--fg);font:15px/1.6 var(--font);background:var(--bg);min-height:100vh;display:flex;flex-direction:column;overflow-x:clip}
a{color:var(--accent);text-underline-offset:.18em}a:hover{color:var(--navy2)}a:focus-visible{outline:2px solid var(--blue2);outline-offset:3px;border-radius:.25rem}
.skip{position:absolute;left:-999px}.skip:focus{left:8px;top:8px;background:var(--panel);padding:4px 8px;z-index:9}
.bar{position:sticky;top:0;z-index:5;background:var(--navy);color:var(--white);box-shadow:0 2px 10px rgba(6,15,35,.25)}
.bar-in{display:flex;align-items:center;gap:1rem 1.5rem;max-width:var(--wrap);margin:0 auto;padding:.45rem var(--gut)}
.brand{display:flex;align-items:center;gap:.65rem;color:var(--white);text-decoration:none;flex-shrink:0}.brand:hover{color:var(--white)}
.logo{width:38px;height:38px;flex-shrink:0;color:var(--cyan)}.mark{display:block;width:38px;height:38px}
.wm{display:flex;flex-direction:column;line-height:1.05}.wm1{font:800 1.15rem/1 var(--display);letter-spacing:-.01em}.wm2{font:600 .62rem/1.3 var(--font);color:#AFC2E6;margin-top:.2rem;max-width:11rem}
.tag{font:600 .68rem/1.3 var(--font);color:#AFC2E6;padding-left:1rem;border-left:1px solid #2A4174;max-width:10.5rem}
.nav{display:flex;align-items:stretch;gap:.15rem;margin-left:auto;overflow-x:auto;scrollbar-width:none}.nav::-webkit-scrollbar{display:none}
.nav a{display:flex;flex-direction:column;align-items:center;gap:.2rem;min-width:4.4rem;padding:.4rem .55rem .35rem;color:#C9D6EE;text-decoration:none;font-size:.74rem;font-weight:600;border-radius:.5rem;border-bottom:2px solid transparent;white-space:nowrap}
.nav a svg{width:20px;height:20px}.nav a:hover{color:var(--white);background:rgba(255,255,255,.06)}.nav a[aria-current="page"]{color:var(--white);border-bottom-color:var(--cyan)}
.bar .q{display:flex;align-items:center;flex-shrink:0}.bar .q input{width:12rem;padding:.45rem .8rem;border-radius:.5rem;border:1px solid #2A4174;background:#102552;color:var(--white);font-size:.85rem}.bar .q input::placeholder{color:#9FB2D6}
.page{flex:1;width:100%}
.crumbs,main,.foot-in{max-width:var(--wrap);margin:0 auto;padding-left:var(--gut);padding-right:var(--gut)}
.crumbs{font-size:.8rem;padding-top:1.1rem;color:var(--muted)}.crumbs a{color:var(--muted)}.crumbs a+a::before{content:"/";margin:0 .5rem;color:var(--line2)}
main{padding-bottom:3rem}main.solo{padding-top:2.5rem;min-height:50vh}main:not(.home-page)>h1{margin:.6rem 0 1.1rem}
h1,h2,h3{font-family:var(--display);line-height:1.22;color:var(--fg)}
h1{font-size:clamp(1.55rem,1.2rem + 1.4vw,2.3rem);font-weight:800;letter-spacing:-.02em}
h2{font-size:1.15rem;font-weight:800;margin:2.25rem 0 .85rem;letter-spacing:-.01em}
h3{font-size:1rem;font-weight:700}
p{margin:.6rem 0}.lede{font-size:1.05rem;max-width:62rem;color:#33425F;margin:.2rem 0 1.2rem}.meta{color:var(--muted);font-size:.85rem}
ul{padding-left:1.2rem}li::marker{color:var(--blue)}
table{border-collapse:separate;border-spacing:0;width:100%;background:var(--panel);font-size:.9rem;border:1px solid var(--line);border-radius:var(--r);overflow:hidden;box-shadow:var(--shadow);margin:0 0 1.25rem}
th,td{border-bottom:1px solid var(--line);padding:.6rem .8rem;text-align:left;vertical-align:top}tr:last-child td{border-bottom:0}tbody tr:hover td{background:#F6F9FE}
th{position:sticky;top:0;background:var(--panel2);font-weight:700;font-size:.72rem;letter-spacing:.06em;text-transform:uppercase;color:var(--muted)}td:first-child,td time{white-space:nowrap}
.scroll{max-height:70vh;overflow:auto;border-radius:var(--r);margin:0 0 1.25rem}.scroll table{margin:0}.cols{columns:3 14rem}
code{font-family:var(--mono);font-size:.85em;background:var(--panel2);border:1px solid var(--line);padding:.05rem .3rem;border-radius:.3rem}
pre{background:var(--navy);color:#DCE6F8;border-radius:var(--r);padding:1rem;overflow:auto}pre code{background:none;border:0;color:inherit}
.badge{display:inline-block;font-size:.72rem;font-weight:700;padding:.1rem .6rem;border-radius:1rem;background:var(--neutral-bg);color:var(--muted);white-space:nowrap}
.ok{background:var(--ok-bg);color:var(--ok-fg)}.warn{background:var(--warn-bg);color:var(--warn-fg)}.bad{background:var(--bad-bg);color:var(--bad-fg)}
.live{background:var(--mint);color:var(--white)}.live::before{content:"●";margin-right:.35em;font-size:.7em}
.btn,.hero-q button{display:inline-flex;align-items:center;justify-content:center;gap:.4rem;font:700 .88rem var(--font);color:var(--white);background:var(--blue);border:0;border-radius:.5rem;padding:.6rem 1.2rem;text-decoration:none;cursor:pointer;box-shadow:0 1px 2px rgba(15,29,58,.15)}.btn:hover,.hero-q button:hover{color:var(--white);background:var(--blue2)}
input,select,textarea{font:inherit;color:var(--fg);background:var(--panel);border:1px solid var(--line2);border-radius:.5rem;padding:.5rem .75rem}input:focus,select:focus,textarea:focus{outline:2px solid var(--blue2);outline-offset:1px}
.hero-q{display:flex;gap:.5rem;max-width:44rem;margin:1rem 0}.hero-q input{flex:1;min-width:0;padding:.7rem 1rem}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(10rem,1fr));gap:1rem;margin:1.25rem 0}.tiles div{background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:.9rem 1.1rem;box-shadow:var(--shadow)}
.tiles dt{font-size:.72rem;letter-spacing:.06em;text-transform:uppercase;color:var(--muted);font-weight:700}.tiles dd{margin:.3rem 0 0;font:800 1.6rem/1.1 var(--display);color:var(--blue)}
.facts{display:grid;grid-template-columns:repeat(auto-fit,minmax(14rem,1fr));gap:.1rem 2rem;background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:1rem 1.25rem;margin:1.25rem 0;box-shadow:var(--shadow)}
.facts div{display:flex;justify-content:space-between;gap:1rem;padding:.45rem 0;border-bottom:1px solid var(--line)}.facts dt{color:var(--muted);font-size:.86rem}.facts dd{margin:0;text-align:right;font-weight:650}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(16rem,1fr));gap:1rem;margin:0 0 1.25rem}.card{background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:1.1rem 1.25rem;box-shadow:var(--shadow)}.card h3{margin:0 0 .5rem}.card p{margin:.4rem 0 0}
.meter{display:flex;flex-direction:column;gap:.3rem;font-size:.8rem;color:var(--muted);min-width:10rem}
progress{appearance:none;width:100%;height:.5rem;border:0;border-radius:1rem;background:var(--line);overflow:hidden}progress::-webkit-progress-bar{background:var(--line)}progress::-webkit-progress-value{background:var(--blue)}progress::-moz-progress-bar{background:var(--blue)}
.chips{list-style:none;padding:0;display:flex;flex-wrap:wrap;gap:.5rem}.chips a{display:inline-block;padding:.3rem .85rem;border:1px solid var(--line2);border-radius:2rem;background:var(--panel);text-decoration:none;font-size:.88rem}.chips a:hover{border-color:var(--blue)}
.checks,.todo,.dl{list-style:none;padding:0}.checks li,.todo li{padding:.3rem 0 .3rem 1.6rem;position:relative}.checks li::before,.todo li::before{position:absolute;left:0;font-weight:800}
.checks .yes::before{content:"✓";color:var(--mint)}.checks .no{color:var(--muted)}.checks .no::before{content:"○";color:var(--warn-fg)}.todo li::before{content:"→";color:var(--blue)}.dl li{padding:.2rem 0}
.filter{width:100%;max-width:26rem;margin:0 0 .8rem}.notice{border-left:3px solid #E0A526;background:var(--warn-bg);padding:.8rem 1.1rem;border-radius:0 var(--r) var(--r) 0;margin:1rem 0}
.btn.ghost{background:var(--panel);color:var(--blue);border:1px solid var(--line2);box-shadow:none}.btn.ghost:hover,.btn.ghost[aria-pressed="true"]{background:#E7EFFC;color:var(--navy2);border-color:var(--blue)}.fav-row{margin:0 0 .4rem}.link-btn{border:0;background:none;color:var(--bad-fg);font:inherit;font-size:.85rem;cursor:pointer;text-decoration:underline}.fav-list{display:grid;gap:.5rem;padding:0;list-style:none}.fav-list li{background:var(--panel);border:1px solid var(--line);border-radius:.5rem;padding:.6rem .9rem}.player{margin:0 0 1.25rem}.player audio{width:100%}.listen-cards{margin-top:1.5rem}.listen-cards h2{margin-top:0}
.pager{display:flex;justify-content:space-between;gap:1rem;flex-wrap:wrap;margin:2rem 0 1rem;padding:1rem 0;border-top:1px solid var(--line)}
.site-foot{background:var(--navy);color:#C2CFE6;margin-top:auto;font-size:.86rem}
.foot-in{display:grid;grid-template-columns:minmax(14rem,1.4fr) repeat(4,minmax(8.5rem,1fr));gap:2rem;padding-top:2.5rem;padding-bottom:2rem}
.foot-brand p{margin:.8rem 0;max-width:22rem;color:#AFC2E6}.foot-brand .brand{margin:0}
.site-foot h2{color:var(--white);font-size:.92rem;margin:0 0 .7rem;padding:0;border:0}.site-foot h2::after{display:none}
.site-foot ul{list-style:none;margin:0;padding:0;display:grid;gap:.35rem}.site-foot a{color:#C2CFE6;text-decoration:none}.site-foot a:hover{color:var(--white);text-decoration:underline}
.foot-gh{display:inline-flex;align-items:center;gap:.45rem;font-weight:700;color:var(--white)!important}
.foot-base{border-top:1px solid #20365F}.foot-base p{max-width:var(--wrap);margin:0 auto;padding:1rem var(--gut);color:#8FA3C8;font-size:.8rem}
@media (max-width:64rem){.tag{display:none}.foot-in{grid-template-columns:repeat(2,minmax(0,1fr))}.foot-brand{grid-column:1/-1}}
@media (max-width:48rem){.bar{position:static}html{scroll-padding-top:1rem}.bar-in{flex-wrap:wrap;gap:.4rem .8rem}.nav{order:3;width:100%;margin:0 calc(var(--gut) * -1);padding:0 var(--gut)}.bar .q{margin-left:auto}.bar .q input{width:9.5rem}.facts div{flex-direction:column;gap:0}.facts dd{text-align:left}}
@media (prefers-reduced-motion:no-preference){a,.nav a{transition:color .15s,background .15s}}"#,
    include_str!("web/directory.css"),
    include_str!("web/studio.css")
);
