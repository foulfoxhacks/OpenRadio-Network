//! Server-rendered, crawlable directory pages. Every page has a unique title and description, a
//! self-referencing canonical URL, breadcrumbs, a JSON-LD graph that mirrors visible content, and
//! `noindex` when it does not yet carry useful information (thin-page rule).
mod coverage;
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
}

pub fn brand() -> &'static Brand {
    static B: OnceLock<Brand> = OnceLock::new();
    B.get_or_init(|| {
        let dir = std::env::var_os("OPENRADIO_ASSETS")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets"));
        let first = |names: &[&str]| {
            names
                .iter()
                .find(|n| dir.join(n).is_file())
                .map(|n| n.to_string())
        };
        let mark =
            first(&["brand/logo-mark.svg", "brand/logo-mark.png"]).map(|n| format!("/assets/{n}"));
        let og = first(&["brand/og-card.png", "brand/og-card.jpg"])
            .map(|n| (format!("/assets/{n}"), png_size(&dir.join(&n))));
        let font = |name: &str, file: &str, w: &str| {
            let url = if dir.join("fonts").join(file).is_file() { format!(",url(/assets/fonts/{file}) format(\"woff2\")") } else { String::new() };
            format!("@font-face{{font-family:\"{name}\";src:local(\"{name}\"){url};font-weight:{w};font-display:swap}}
")
        };
        let css = font("Orbitron", "orbitron.woff2", "400 900") + &font("Montserrat", "montserrat.woff2", "100 900") + CSS;
        Brand { dir, mark, og, css }
    })
}

/// Width and height from a PNG header, for `og:image:width`/`height`.
fn png_size(p: &std::path::Path) -> Option<(u32, u32)> {
    let b = std::fs::read(p).ok()?;
    if b.len() < 24 || &b[..8] != b"\x89PNG\r\n\x1a\n" {
        return None;
    }
    let n = |i: usize| u32::from_be_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
    Some((n(16), n(20)))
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
    match std::fs::read(brand().dir.join(&dir).join(&file)) {
        Ok(bytes) => (
            [
                (header::CONTENT_TYPE, ctype),
                (header::CACHE_CONTROL, "public, max-age=86400"),
            ],
            bytes,
        )
            .into_response(),
        Err(_) => missing(),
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
        json!({"@type": "WebSite", "@id": format!("{base}/#website"), "url": format!("{base}/"), "name": "Open-Radio Network", "publisher": {"@id": format!("{base}/#publisher")}, "inLanguage": "en"}),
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
        format!(r#"<link rel="icon" href="{m}">"#)
    });
    let mark = b.mark.as_ref().map_or(String::new(), |m| {
        format!(r#"<img class="mark" src="{m}" alt="" width="36" height="36">"#)
    });
    let (card, social) = match &b.og {
        Some((u, size)) => (
            "summary_large_image",
            format!(
                r#"<meta property="og:image" content="{base}{u}">{}<meta property="og:image:alt" content="Open-Radio Network logo"><meta name="twitter:image" content="{base}{u}">"#,
                size.map_or(String::new(), |(w, h)| format!(
                    r#"<meta property="og:image:width" content="{w}"><meta property="og:image:height" content="{h}">"#
                ))
            ),
        ),
        None => ("summary", String::new()),
    };
    Html(format!(
        r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{t} · Open-Radio Network</title>
<meta name="description" content="{d}">
<link rel="canonical" href="{canonical}">{robots}
<meta name="author" content="{PUBLISHER}"><meta name="publisher" content="{PUBLISHER}">
<meta property="og:type" content="website"><meta property="og:site_name" content="Open-Radio Network"><meta property="og:title" content="{t}"><meta property="og:description" content="{d}"><meta property="og:url" content="{canonical}">
<meta name="twitter:card" content="{card}"><meta name="twitter:title" content="{t}"><meta name="twitter:description" content="{d}">{social}
<meta name="theme-color" content="#101A33">{icon}
<link rel="stylesheet" href="/assets/site.css"><link rel="alternate" type="text/plain" title="LLM summary" href="/llms.txt">
<script type="application/ld+json">{ld}</script><script src="/assets/site.js" defer></script></head>
<body><a class="skip" href="#main">Skip to content</a>
<header class="bar"><nav aria-label="Primary"><a class="brand" href="/" aria-label="Open-Radio Network home">{mark}<span class="wm"><span class="wm1">OPEN-RADIO</span><span class="wm2">NETWORK</span></span></a><a href="/countries/">Directory</a><a href="/coverage/">Coverage</a><a href="/systems/">Systems</a><a href="/tools/sdrtrunk/">SDRTrunk Studio</a><a href="/api/docs/">API</a><a href="/about/sources/">Sources</a><form class="q" action="/search/" role="search"><input type="search" name="q" placeholder="Search" aria-label="Search the directory"></form></nav></header>
{nav}
<main id="main"{home_class}>{heading}
{body}</main>
<footer><p>Free and open radio reference published by {PUBLISHER}. Every record shows its source and verification status. <a href="/about/sources/">Source registry</a> · <a href="{REPO_URL}">Source code (AGPL-3.0-or-later)</a></p></footer>
</body></html>"##,
        robots = if p.index {
            ""
        } else {
            "\n<meta name=\"robots\" content=\"noindex,follow\">"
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
        body = p.body
    ))
}

pub fn missing() -> Response {
    (StatusCode::NOT_FOUND, Html("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Not found · Open-Radio Network</title><meta name=\"robots\" content=\"noindex\"></head><body><h1>Not found</h1><p><a href=\"/\">Open-Radio Network home</a></p></body></html>")).into_response()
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
const SEARCH_FORM: &str = r#"<form class="hero-q" action="/search/" role="search"><input type="search" name="q" value="{q}" placeholder="County, system, talkgroup or frequency" aria-label="Search the directory" maxlength="80" required><button>Search</button></form>"#;

const HOME_TITLE: &str = "Open radio communications directory";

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
<h1 id="home-title">Radio information. <span>Open to everyone.</span></h1>
<p class="fp-sub">A free, community-maintained alternative to RadioReference and Broadcastify, built on public records and official sources.</p>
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
            ("FIPS 39049", "39049"),
        ]
        .iter()
        .map(|(label, q)| format!(r#"<a href="/search/?q={}">{}</a>"#, enc(q), esc(label)))
        .collect::<String>(),
    );

    // Map + statewide networks
    let _ = write!(
        body,
        r#"<div class="fp-row fp-row-map"><section class="fp-card" aria-labelledby="map-title"><header class="fp-head"><h2 id="map-title">Browse by location</h2><p>Select a state for its counties, systems and FCC licences. Colour shows county research progress.</p></header>{}</section>
<section class="fp-card" aria-labelledby="nets-title"><header class="fp-head"><h2 id="nets-title">Statewide networks</h2><p>{} states with a shared public-safety radio network, each cited to the state agency behind it.</p></header><ul class="fp-nets">"#,
        us_tile_map(&st),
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
        r#"<section class="fp-card" aria-labelledby="db-title"><header class="fp-head fp-head-row"><h2 id="db-title">Explore the database</h2><p>Every figure below is a live count from the published data.</p></header><ul class="fp-cats">
<li><a href="/search/?q=155.475"><strong>{}</strong><span>Licensed frequencies</span><small>Search any frequency in MHz</small></a></li>
<li><a href="/search/?q=WPKY337"><strong>{}</strong><span>FCC licences</span><small>Public-safety licences by callsign</small></a></li>
<li><a href="/systems/"><strong>{}</strong><span>Radio systems</span><small>Trunked and statewide networks</small></a></li>
{}
<li><a href="/coverage/"><strong>{}</strong><span>Counties</span><small>Every US county equivalent tracked</small></a></li>
<li><a href="/about/sources/"><strong>{}</strong><span>Sources</span><small>Registry of cited publishers</small></a></li>
</ul></section>"#,
        num(all.frequencies),
        num(all.licenses),
        num(all.systems),
        if all.talkgroups > 0 {
            format!(
                r#"<li><a href="/systems/"><strong>{}</strong><span>Talkgroups</span><small>Decimal and hex IDs with aliases</small></a></li>"#,
                num(all.talkgroups)
            )
        } else {
            format!(
                r#"<li><a href="/systems/"><strong>{}</strong><span>Statewide networks</span><small>Shared first-responder networks</small></a></li>"#,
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
    body.push_str(r#"<div class="fp-row fp-row-upd"><section class="fp-card" aria-labelledby="upd-title"><header class="fp-head fp-head-row"><h2 id="upd-title">Recent database updates</h2><a href="/systems/">View all systems →</a></header><div class="fp-table"><table><thead><tr><th scope="col">Date</th><th scope="col">Location</th><th scope="col">Update</th></tr></thead><tbody>"#);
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
        r#"</tbody></table></div></section><section class="fp-card fp-progress" aria-labelledby="prog-title"><header class="fp-head"><h2 id="prog-title">Research progress</h2><p>Counties with cited radio research, out of every US county equivalent.</p></header>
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
<section class="fp-card" aria-labelledby="exp-title"><header class="fp-head"><h2 id="exp-title">Radio programming &amp; exports</h2><p>Take published data straight into your scanner software.</p></header>
<a class="fp-tool" href="/tools/sdrtrunk/"><strong>SDRTrunk playlist builder</strong><span>Pick sites and talkgroups, preview, and download validated SDRTrunk XML.</span></a>
<a class="fp-tool" href="/tools/sdrtrunk/check/"><strong>Playlist checker</strong><span>Validate an SDRTrunk XML file or compare two in your browser; nothing is uploaded.</span></a></section>
<section class="fp-card" aria-labelledby="api-title"><header class="fp-head"><h2 id="api-title">Open API</h2><p>JSON with source attribution on every record. No key, no sign-up.</p></header>
<ul class="fp-list"><li><code>/api/v1/coverage</code> county research status</li><li><code>/api/v1/systems</code> systems, sites and talkgroups</li><li><code>/api/v1/licenses</code> by county, callsign or MHz</li><li><code>/api/v1/frequencies</code> and <code>/talkgroups</code></li><li><code>/api/v1/openapi.json</code> full specification</li></ul>
<p class="fp-more"><a href="/api/docs/">API documentation →</a></p></section>
<section class="fp-card" aria-labelledby="con-title"><header class="fp-head"><h2 id="con-title">Contribute</h2><p>Corrections need a source anyone can check. Scanner-hobby databases are not accepted as sources.</p></header>
<ul class="fp-list fp-ticks"><li>Report a wrong or missing record from its page</li><li>Cite an official publication or public record</li><li>Review the source policy before submitting</li></ul>"#);
    let _ = write!(
        body,
        r#"<p class="fp-cta"><a class="btn" href="{REPO_URL}/issues/new?template=data-correction.yml" rel="nofollow">Submit a correction</a> <a href="/about/sources/">Source policy</a></p></section></div>"#
    );

    render(&st, Page {
        title: HOME_TITLE.into(),
        desc: "Free, community-maintained directory of public radio systems, FCC licences, frequencies and talkgroups for every US county, with source attribution and an open API.".into(),
        path: "/".into(), crumbs: vec![home_crumb()], index: true, body, ld: vec![], modified: None,
    })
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
        let s = stats(st, Some(&r.code));
        let pct = ((s.assessed + s.in_progress) * 100)
            .checked_div(s.counties)
            .unwrap_or(0);
        let tier = match pct {
            0 => "t0",
            1..=49 => "t1",
            50..=99 => "t2",
            _ => "t3",
        };
        let (px, py) = (u32::from(*x) * (w + gap), u32::from(*y) * (w + gap));
        let _ = write!(
            out,
            r#"<a href="{}" aria-label="{}: {} of {} counties researched or in progress"><rect class="{tier}" x="{px}" y="{py}" width="{w}" height="{w}" rx="6"/><text x="{}" y="{}">{code}</text></a>"#,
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
    let mut body = format!(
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
    let _ = write!(
        body,
        r#"<h2>County inventory</h2><p><a href="/coverage/?region={}&amp;status=all#counties">Filter this region in the coverage explorer</a></p>{}<div class="scroll"><table id="counties"><thead><tr><th scope="col">County</th><th scope="col">FIPS</th><th scope="col">Assessment</th><th scope="col">Statewide system</th><th scope="col">Independent systems</th><th scope="col">FCC frequencies</th></tr></thead><tbody>"#,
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
        r#"<p class="lede">{} is in {}, {} (FIPS {}). Open-Radio Network assessment status: {}.</p>{}"#,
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
        ])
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
    if let (Some(l), Some(sm)) = (lic, &lsum) {
        body.push_str(&license_section(l, &name, sm, lp, &path));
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
        r#"<p class="lede">{name} is a {scope} {proto} radio system in {region}, operated by {op}. Open-Radio Network documents {ns} site(s) and {nt} talkgroup(s) for it. Verification status: {v}. Last updated: {m}. Live feeds: none authorized yet.</p>"#,
        name = esc(&s.name),
        scope = esc(&s.scope),
        proto = s.protocol.label(),
        region = esc(&r.name),
        op = esc(operator),
        ns = s.sites.len(),
        nt = s.talkgroups.len(),
        v = badge(s.verification),
        m = modified.as_deref().unwrap_or("unknown")
    );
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
    let _ = write!(
        body,
        r#"</tbody></table><h2>Download</h2><ul class="dl"><li><a href="/api/v1/systems/{0}">System record (JSON)</a></li><li><a href="/api/v1/systems/{0}/sites">Sites (JSON)</a></li><li><a href="/api/v1/systems/{0}/talkgroups">Talkgroups (JSON)</a></li><li>{xml}</li></ul><p>{1}</p>"#,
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
        let mut hits = 0;
        let ks: Vec<&County> = st
            .counties
            .iter()
            .filter(|k| has(&k.name) || k.fips == q)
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
                "<p>No records match “{}”. Counties match by name or five-digit FIPS code, systems by name or operator, talkgroups by decimal or 0x-prefixed hexadecimal ID, alpha tag, description or agency, frequencies by exact MHz or Hz, and FCC licences by callsign or exact frequency.</p>",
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
        let try_it = if path.ends_with(".xml") {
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
            "<tr><td>{name}</td><td>{}</td><td>{}</td><td>{}</td><td>{public}</td><td>{}</td></tr>",
            esc(&label(s.class)),
            esc(&label(s.acquisition)),
            esc(s.license.as_deref().unwrap_or("—")),
            esc(&s.last_policy_review)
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
const JS: &str = r##"document.querySelectorAll("[data-filter]").forEach(i=>{i.hidden=false;const rows=[...document.querySelectorAll("#"+i.dataset.filter+" tbody tr")];i.addEventListener("input",()=>{const q=i.value.trim().toLowerCase();rows.forEach(r=>r.hidden=!!q&&!r.textContent.toLowerCase().includes(q))})});"##;

/// Design tokens: dense, console-style layout; WCAG AA contrast in both schemes.
const CSS: &str = concat!(
    r#":root{color-scheme:dark;--midnight:#101A33;--cyan:#16C7E8;--blue:#2878E7;--violet:#7657D6;--mint:#49D6B0;--white:#F7FAFF;
--bg:#0B1226;--panel:#121D3B;--panel2:#18254A;--fg:var(--white);--muted:#A7B3D1;--line:#26355F;--accent:var(--cyan);
--grad:linear-gradient(90deg,var(--cyan),var(--blue) 50%,var(--violet));
--ok-bg:rgba(73,214,176,.14);--ok-fg:var(--mint);--warn-bg:rgba(242,190,80,.14);--warn-fg:#F2BE50;--bad-bg:rgba(255,107,129,.14);--bad-fg:#FF8A9B;--neutral-bg:#223158;
--font:"Montserrat",system-ui,-apple-system,"Segoe UI",sans-serif;--display:"Orbitron","Montserrat",system-ui,sans-serif;--mono:ui-monospace,SFMono-Regular,Consolas,monospace;--r:.75rem}
*{box-sizing:border-box}
body{margin:0;color:var(--fg);font:15px/1.6 var(--font);background:radial-gradient(70rem 40rem at 90% -15%,rgba(118,87,214,.28),transparent 60%),radial-gradient(55rem 32rem at -10% -5%,rgba(22,199,232,.14),transparent 60%),var(--bg);background-attachment:fixed;min-height:100vh}
a{color:var(--accent);text-underline-offset:.18em}a:hover{color:var(--white)}a:focus-visible{outline:2px solid var(--cyan);outline-offset:3px;border-radius:.25rem}
.skip{position:absolute;left:-999px}.skip:focus{left:8px;top:8px;background:var(--panel);padding:4px 8px;z-index:9}
.bar{position:sticky;top:0;z-index:5;background:rgba(16,26,51,.82);backdrop-filter:blur(10px);border-bottom:1px solid var(--line);box-shadow:0 1px 0 rgba(22,199,232,.15)}
.bar nav{display:flex;flex-wrap:wrap;align-items:center;gap:.35rem 1.4rem;max-width:80rem;margin:0 auto;padding:.55rem 1rem}
.bar nav a{color:var(--muted);text-decoration:none;font-weight:600;font-size:.9rem}.bar nav a:hover{color:var(--cyan)}
.bar .brand{display:flex;align-items:center;gap:.6rem;margin-right:auto;color:var(--white)}.mark{display:block;width:36px;height:36px}
.wm{display:flex;flex-direction:column;line-height:1}.wm1{font:800 1.02rem/1 var(--display);letter-spacing:.05em;color:var(--white)}
.wm2{font:700 .56rem/1 var(--display);letter-spacing:.62em;margin-top:.3rem;background:var(--grad);-webkit-background-clip:text;background-clip:text;color:transparent}
.crumbs,main,footer{max-width:80rem;margin:0 auto;padding:0 1rem}.crumbs{font-size:.8rem;padding-top:.9rem;color:var(--muted)}.crumbs a{color:var(--muted)}.crumbs a+a::before{content:"/";margin:0 .45rem;color:var(--line)}
h1,h2,h3{font-family:var(--display);letter-spacing:.02em;line-height:1.2}
h1{font-size:clamp(1.5rem,1.1rem + 1.6vw,2.3rem);font-weight:800;margin:.8rem 0 .6rem}
h2{font-size:1.05rem;font-weight:700;margin:2rem 0 .7rem;padding-bottom:.4rem;border-bottom:1px solid var(--line);position:relative}
h2::after{content:"";position:absolute;left:0;bottom:-1px;width:3.5rem;height:2px;background:var(--grad)}
.lede{font-size:1.06rem;max-width:62rem;color:#DCE3F5}.meta{color:var(--muted);font-size:.85rem}
ul{padding-left:1.2rem}li::marker{color:var(--blue)}
table{border-collapse:separate;border-spacing:0;width:100%;background:var(--panel);font-size:.9rem;border:1px solid var(--line);border-radius:var(--r);overflow:hidden}
th,td{border-bottom:1px solid var(--line);padding:.45rem .65rem;text-align:left;vertical-align:top}tr:last-child td{border-bottom:0}tbody tr:hover td{background:rgba(40,120,231,.08)}
th{position:sticky;top:0;background:var(--panel2);font-weight:700;font-size:.72rem;letter-spacing:.08em;text-transform:uppercase;color:var(--muted)}td:first-child{white-space:nowrap}
.scroll{max-height:70vh;overflow:auto;border-radius:var(--r)}.cols{columns:3 14rem}code{font-family:var(--mono);font-size:.85em;background:var(--panel2);padding:.05rem .3rem;border-radius:.3rem}
pre{background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:.8rem;overflow:auto}
.badge{display:inline-block;font-size:.72rem;font-weight:700;padding:.05rem .55rem;border-radius:1rem;background:var(--neutral-bg);color:var(--muted);white-space:nowrap}
.ok{background:var(--ok-bg);color:var(--ok-fg)}.warn{background:var(--warn-bg);color:var(--warn-fg)}.bad{background:var(--bad-bg);color:var(--bad-fg)}
.live{background:var(--violet);color:var(--white)}.live::before{content:"●";margin-right:.35em;font-size:.7em}
footer{margin-top:3rem;padding-top:1rem;padding-bottom:2rem;color:var(--muted);font-size:.85rem;border-top:1px solid var(--line)}
.btn,.hero-q button{display:inline-block;font:700 .85rem var(--font);color:var(--midnight);background:var(--grad);border:0;border-radius:2rem;padding:.5rem 1.1rem;text-decoration:none;cursor:pointer}.btn:hover,.hero-q button:hover{color:var(--midnight);filter:brightness(1.12)}
input,select{font:inherit;color:var(--fg);background:var(--panel);border:1px solid var(--line);border-radius:.5rem;padding:.45rem .7rem}input:focus,select:focus{outline:2px solid var(--cyan);outline-offset:1px}
.bar .q input{width:11rem;padding:.3rem .7rem;border-radius:2rem;font-size:.85rem}
.hero-q{display:flex;gap:.5rem;max-width:40rem;margin:1rem 0}.hero-q input{flex:1;padding:.65rem 1rem;border-radius:2rem}
.tiles{display:grid;grid-template-columns:repeat(auto-fit,minmax(9.5rem,1fr));gap:.75rem;margin:1.2rem 0}.tiles div{background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:.8rem 1rem}
.tiles dt{font-size:.7rem;letter-spacing:.08em;text-transform:uppercase;color:var(--muted)}.tiles dd{margin:.2rem 0 0;font:800 1.6rem/1.1 var(--display);background:var(--grad);-webkit-background-clip:text;background-clip:text;color:transparent}
.facts{display:grid;grid-template-columns:repeat(auto-fit,minmax(13rem,1fr));gap:.1rem 1.5rem;background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:.8rem 1rem;margin:1rem 0}
.facts div{display:flex;justify-content:space-between;gap:1rem;padding:.35rem 0;border-bottom:1px dashed var(--line)}.facts dt{color:var(--muted);font-size:.85rem}.facts dd{margin:0;text-align:right;font-weight:600}
.cards{display:grid;grid-template-columns:repeat(auto-fit,minmax(16rem,1fr));gap:1rem}.card{background:var(--panel);border:1px solid var(--line);border-radius:var(--r);padding:1rem 1.1rem}.card h3{font-size:.95rem;margin:0 0 .5rem}.card p{margin:.4rem 0 0}
.meter{display:flex;flex-direction:column;gap:.3rem;font-size:.8rem;color:var(--muted);min-width:10rem}
progress{appearance:none;width:100%;height:.5rem;border:0;border-radius:1rem;background:var(--panel2);overflow:hidden}progress::-webkit-progress-bar{background:var(--panel2)}progress::-webkit-progress-value{background:var(--grad)}progress::-moz-progress-bar{background:var(--grad)}
.chips{list-style:none;padding:0;display:flex;flex-wrap:wrap;gap:.5rem}.chips a{display:inline-block;padding:.25rem .8rem;border:1px solid var(--line);border-radius:2rem;background:var(--panel);text-decoration:none;font-size:.88rem}
.checks,.todo,.dl{list-style:none;padding:0}.checks li,.todo li{padding:.3rem 0 .3rem 1.6rem;position:relative}.checks li::before,.todo li::before{position:absolute;left:0;font-weight:800}
.checks .yes::before{content:"✓";color:var(--mint)}.checks .no{color:var(--muted)}.checks .no::before{content:"○";color:var(--warn-fg)}.todo li::before{content:"→";color:var(--cyan)}.dl li{padding:.2rem 0}
.filter{width:100%;max-width:26rem;margin:0 0 .7rem}.notice{border-left:3px solid var(--warn-fg);background:var(--warn-bg);padding:.7rem 1rem;border-radius:0 var(--r) var(--r) 0}
.pager{display:flex;justify-content:space-between;gap:1rem;flex-wrap:wrap;margin:2rem 0 1rem;padding:.8rem 0;border-top:1px solid var(--line)}
@media (max-width:40rem){.bar .q{order:9;width:100%}.bar .q input{width:100%}.facts div{flex-direction:column;gap:0}.facts dd{text-align:left}}
@media (prefers-reduced-motion:no-preference){a,.bar nav a{transition:color .15s}}"#,
    include_str!("web/directory.css"),
    include_str!("web/studio.css")
);
