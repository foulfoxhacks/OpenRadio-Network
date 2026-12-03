//! Server-rendered, crawlable directory pages. Every page has a unique title and description, a
//! self-referencing canonical URL, breadcrumbs, a JSON-LD graph that mirrors visible content, and
//! `noindex` when it does not yet carry useful information (thin-page rule).
use crate::{AppState, PUBLISHER, REPO_URL, Store};
use axum::{
    Router,
    extract::{Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use openradio_types::{
    AssessmentStatus, Country, County, Presence, RadioSystem, Region, last_modified,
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
        Brand { dir, mark, og }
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
        .route("/countries/", get(countries))
        .route("/countries/{country}/", get(country))
        .route("/countries/{country}/{region}/", get(region))
        .route("/countries/{country}/{region}/{county}/", get(county))
        .route("/systems/", get(systems))
        .route("/systems/{slug}/", get(system))
        .route("/tools/sdrtrunk/", get(sdrtrunk_tool))
        .route("/api/docs/", get(api_docs))
        .route("/about/sources/", get(sources))
        .route(
            "/assets/site.css",
            get(|| async {
                (
                    [
                        (header::CONTENT_TYPE, "text/css; charset=utf-8"),
                        (header::CACHE_CONTROL, "public, max-age=3600"),
                    ],
                    CSS,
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
<script type="application/ld+json">{ld}</script></head>
<body><a class="skip" href="#main">Skip to content</a>
<header class="bar"><nav aria-label="Primary"><a class="brand" href="/" aria-label="Open-Radio Network home">{mark}<span class="wm"><span class="wm1">OPEN-RADIO</span><span class="wm2">NETWORK</span></span></a><a href="/countries/">Explore</a><a href="/systems/">Systems</a><a href="/tools/sdrtrunk/">Playlist Builder</a><a href="/api/docs/">API</a><a href="/about/sources/">Sources</a></nav></header>
<nav class="crumbs" aria-label="Breadcrumb">{nav}</nav>
<main id="main"><h1>{t}</h1>
{body}</main>
<footer><p>Free and open radio reference published by {PUBLISHER}. Every record shows its source and verification status. <a href="/about/sources/">Source registry</a> · <a href="{REPO_URL}">Source code (AGPL-3.0-or-later)</a></p></footer>
</body></html>"##,
        robots = if p.index {
            ""
        } else {
            "\n<meta name=\"robots\" content=\"noindex,follow\">"
        },
        nav = nav.join(""),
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

async fn home(State(st): State<AppState>) -> Html<String> {
    let mut body = String::from(
        r#"<p class="tagline">Listen <span>•</span> Connect <span>•</span> Broadcast</p><p class="lede">Open-Radio Network is a free, community-maintained directory of public radio systems, sites, frequencies and talkgroups, with an open API and SDRTrunk playlist tools. No subscription is required for reference data or the API.</p><h2>Explore by location</h2><ul class="cols">"#,
    );
    for c in &st.countries {
        for r in &c.regions {
            let _ = write!(
                body,
                r#"<li><a href="{}">{}, {}</a></li>"#,
                Store::region_path(c, r),
                esc(&r.name),
                esc(&c.name)
            );
        }
    }
    let _ = write!(
        body,
        r#"</ul><h2>What is in the directory?</h2><p>{} radio system(s) and {} county records across {} region(s). Records are added only from openly reusable public sources, licensed sources and verified community contributions; see the <a href="/about/sources/">source registry</a>.</p><h2>For developers</h2><p>The <a href="/api/docs/">public API</a> is free and needs no key.</p>"#,
        st.systems.len(),
        st.counties.len(),
        st.countries.iter().map(|c| c.regions.len()).sum::<usize>()
    );
    render(&st, Page { title: "Open radio communications directory".into(), desc: "Free, community-maintained directory of public radio systems, frequencies and talkgroups, with an open API.".into(),
        path: "/".into(), crumbs: vec![home_crumb()], index: true, body, ld: vec![], modified: None })
}

async fn countries(State(st): State<AppState>) -> Html<String> {
    let mut body = String::from(
        "<p>Countries with directory data. Coverage begins with an Ohio pilot and expands region by region.</p><ul>",
    );
    for c in &st.countries {
        let _ = write!(
            body,
            r#"<li><a href="{}">{}</a> — {} region(s)</li>"#,
            Store::country_path(c),
            esc(&c.name),
            c.regions.len()
        );
    }
    body.push_str("</ul>");
    render(
        &st,
        Page {
            title: "Countries".into(),
            desc: "Browse the Open-Radio Network directory by country.".into(),
            path: "/countries/".into(),
            crumbs: vec![home_crumb(), ("Countries".into(), "/countries/".into())],
            index: true,
            body,
            ld: vec![],
            modified: None,
        },
    )
}

async fn country(State(st): State<AppState>, Path(slug): Path<String>) -> Response {
    let Some(c) = st.countries.iter().find(|c| c.slug == slug) else {
        return missing();
    };
    let mut body = format!(
        "<p>{} region(s) of {} currently have directory data.</p><ul>",
        c.regions.len(),
        esc(&c.name)
    );
    for r in &c.regions {
        let _ = write!(
            body,
            r#"<li><a href="{}">{}</a> ({})</li>"#,
            Store::region_path(c, r),
            esc(&r.name),
            esc(&r.kind)
        );
    }
    body.push_str("</ul>");
    let path = Store::country_path(c);
    render(
        &st,
        Page {
            title: format!("Radio systems in {}", c.name),
            desc: format!(
                "Radio reference data for {} by region, with sources and verification status.",
                c.name
            ),
            path: path.clone(),
            crumbs: vec![
                home_crumb(),
                ("Countries".into(), "/countries/".into()),
                (c.name.clone(), path),
            ],
            index: true,
            body,
            ld: vec![json!({"@type": "Country", "name": c.name, "identifier": c.code})],
            modified: None,
        },
    )
    .into_response()
}

async fn region(State(st): State<AppState>, Path((cs, rs)): Path<(String, String)>) -> Response {
    let Some((c, r)) = find_region(&st, &cs, &rs) else {
        return missing();
    };
    let counties: Vec<&County> = st.counties.iter().filter(|k| k.region == r.code).collect();
    let assessed = counties
        .iter()
        .filter(|k| k.assessment.status == AssessmentStatus::Assessed)
        .count();
    let systems: Vec<&RadioSystem> = st.systems.iter().filter(|s| s.region == r.code).collect();
    let mut body = format!(
        r#"<p class="lede">{name} has {n} counties in the Open-Radio Network inventory; {assessed} have been assessed so far. {ns} radio system record(s) are published for {name}. Unassessed counties are not claimed to have, or lack, any particular system.</p><h2>Radio systems in {name}</h2>"#,
        name = esc(&r.name),
        n = counties.len(),
        ns = systems.len()
    );
    if systems.is_empty() {
        body.push_str("<p>No systems published yet.</p>")
    } else {
        body.push_str(r#"<table><thead><tr><th scope="col">System</th><th scope="col">Scope</th><th scope="col">Protocol</th><th scope="col">Verification</th></tr></thead><tbody>"#);
        for s in &systems {
            let _ = write!(
                body,
                r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                Store::system_path(s),
                esc(&s.name),
                esc(&s.scope),
                s.protocol.label(),
                badge(s.verification)
            );
        }
        body.push_str("</tbody></table>");
    }
    let _ = write!(
        body,
        r#"<h2>County inventory</h2><div class="scroll"><table><thead><tr><th scope="col">County</th><th scope="col">FIPS</th><th scope="col">Assessment</th><th scope="col">Statewide system</th><th scope="col">Independent systems</th></tr></thead><tbody>"#
    );
    for k in &counties {
        let _ = write!(
            body,
            r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            st.county_path(k),
            esc(&k.display_name()),
            k.fips,
            badge(k.assessment.status),
            badge(k.assessment.statewide_system_presence),
            badge(k.assessment.independent_systems)
        );
    }
    body.push_str(r#"</tbody></table></div><p class="meta">County names and FIPS codes: US Census Bureau.</p>"#);
    let path = Store::region_path(c, r);
    render(&st, Page { title: format!("{} radio systems and counties", r.name), desc: format!("Radio systems, sites and talkgroups in {} with source and verification status for every record.", r.name),
        path: path.clone(), crumbs: vec![home_crumb(), (c.name.clone(), Store::country_path(c)), (r.name.clone(), path)], index: true, body,
        ld: vec![json!({"@type": "AdministrativeArea", "name": r.name, "identifier": r.code, "containedInPlace": {"@type": "Country", "name": c.name}})], modified: None }).into_response()
}

async fn county(
    State(st): State<AppState>,
    Path((cs, rs, ks)): Path<(String, String, String)>,
) -> Response {
    let Some((c, r)) = find_region(&st, &cs, &rs) else {
        return missing();
    };
    let Some(k) = st
        .counties
        .iter()
        .find(|k| k.region == r.code && k.slug == ks)
    else {
        return missing();
    };
    let local: Vec<&RadioSystem> = st.systems_in_county(k).collect();
    let name = k.display_name();
    let mut body = format!(
        r#"<p class="lede">{} is in {}, {} (FIPS {}). Open-Radio Network assessment status: {}.</p>"#,
        esc(&name),
        esc(&r.name),
        esc(&c.name),
        k.fips,
        badge(k.assessment.status)
    );
    if let Some(n) = &k.assessment.notes {
        let _ = write!(body, "<p>{}</p>", esc(n));
    }
    if local.is_empty() {
        let _ = write!(
            body,
            r#"<p>No county-specific records have been verified yet. Statewide systems may still serve this county; see <a href="{}">{}</a>.</p>"#,
            Store::region_path(c, r),
            esc(&r.name)
        );
    } else {
        body.push_str("<h2>Systems with records in this county</h2><ul>");
        for s in &local {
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
    if k.assessment.statewide_system_presence == Presence::Unknown {
        body.push_str(
            "<p>Statewide system participation in this county has not been assessed.</p>",
        );
    }
    let _ = write!(
        body,
        r#"<p><a href="{}">All {} counties</a> · <a href="/api/v1/talkgroups?region={}&amp;county={}">Talkgroups (JSON)</a></p>"#,
        Store::region_path(c, r),
        esc(&r.name),
        r.code,
        k.slug
    );
    let path = st.county_path(k);
    render(&st, Page { title: format!("{name}, {} radio", r.name), desc: format!("Radio systems and talkgroups recorded for {name}, {}, with sources and verification status.", r.name),
        path: path.clone(), crumbs: vec![home_crumb(), (c.name.clone(), Store::country_path(c)), (r.name.clone(), Store::region_path(c, r)), (name.clone(), path)],
        index: st.county_indexable(k), body, modified: k.assessment.assessed_at.clone(),
        ld: vec![json!({"@type": "AdministrativeArea", "name": name, "identifier": k.fips, "containedInPlace": {"@type": "AdministrativeArea", "name": r.name}})] }).into_response()
}

async fn systems(State(st): State<AppState>) -> Html<String> {
    let mut body = String::from(
        r#"<p>All published radio systems. Each record lists its sources and verification status.</p><table><thead><tr><th scope="col">System</th><th scope="col">Region</th><th scope="col">Protocol</th><th scope="col">Sites</th><th scope="col">Talkgroups</th><th scope="col">Verification</th></tr></thead><tbody>"#,
    );
    for s in &st.systems {
        let region = st
            .region(&s.region)
            .map(|(_, r)| r.name.as_str())
            .unwrap_or(&s.region);
        let _ = write!(
            body,
            r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            Store::system_path(s),
            esc(&s.name),
            esc(region),
            s.protocol.label(),
            s.sites.len(),
            s.talkgroups.len(),
            badge(s.verification)
        );
    }
    body.push_str("</tbody></table>");
    render(
        &st,
        Page {
            title: "Radio systems".into(),
            desc: "Index of public radio systems in the Open-Radio Network directory.".into(),
            path: "/systems/".into(),
            crumbs: vec![home_crumb(), ("Systems".into(), "/systems/".into())],
            index: true,
            body,
            ld: vec![],
            modified: None,
        },
    )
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
    let _ = write!(body, "<h2>Sites ({})</h2>", s.sites.len());
    if s.sites.is_empty() {
        body.push_str("<p>No sites have been verified and published yet.</p>")
    } else {
        body.push_str(r#"<table><thead><tr><th scope="col">Site</th><th scope="col">County</th><th scope="col">Control channels (MHz)</th><th scope="col">Status</th></tr></thead><tbody>"#);
        for x in &s.sites {
            let county = x
                .county
                .as_deref()
                .and_then(|k| st.county(&s.region, k))
                .map(|k| k.display_name())
                .unwrap_or_else(|| "—".into());
            let _ = write!(
                body,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&x.name),
                esc(&county),
                x.control_channels
                    .iter()
                    .map(|f| f.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                badge(x.verification)
            );
        }
        body.push_str("</tbody></table>");
    }
    let _ = write!(body, "<h2>Talkgroups ({})</h2>", s.talkgroups.len());
    if s.talkgroups.is_empty() {
        body.push_str("<p>No talkgroups have been verified and published yet.</p>")
    } else {
        body.push_str(r#"<table><thead><tr><th scope="col">DEC</th><th scope="col">Alpha tag</th><th scope="col">Description</th><th scope="col">Category</th><th scope="col">Status</th></tr></thead><tbody>"#);
        for t in &s.talkgroups {
            let _ = write!(
                body,
                "<tr><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}{}</td></tr>",
                t.id.get(),
                esc(&t.alpha_tag),
                esc(t.description.as_deref().unwrap_or("")),
                esc(t.category.as_deref().unwrap_or("")),
                badge(t.verification),
                if t.encrypted {
                    r#" <span class="badge neutral">encrypted</span>"#
                } else {
                    ""
                }
            );
        }
        body.push_str("</tbody></table>");
    }
    body.push_str("<h2>Sources</h2><ul>");
    for p in &s.provenance {
        let src = st.registry.get(&p.source_id);
        let _ = write!(
            body,
            "<li>{} — observed {}{}{}</li>",
            esc(src.map(|x| x.name.as_str()).unwrap_or(&p.source_id)),
            esc(&p.observed_at),
            p.source_ref
                .as_deref()
                .map(|u| format!(r#" · <a href="{0}" rel="nofollow">{0}</a>"#, esc(u)))
                .unwrap_or_default(),
            p.notes
                .as_deref()
                .map(|n| format!(" · {}", esc(n)))
                .unwrap_or_default()
        );
    }
    let _ = write!(
        body,
        r#"</ul><p><a href="/api/v1/systems/{0}">JSON record</a> · <a href="/tools/sdrtrunk/">SDRTrunk playlist builder</a></p>"#,
        s.slug
    );
    let path = Store::system_path(s);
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
                "{} ({}): sites, talkgroups, sources and verification status.",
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

async fn sdrtrunk_tool(State(st): State<AppState>) -> Html<String> {
    let mut body = format!(
        r#"<p class="lede">Generate an SDRTrunk playlist (version 4 XML) for any system that has verified control channels. The format follows {}. Import the file in SDRTrunk's playlist editor.</p>
<p>Each link below downloads a playlist. Optional query parameters: <code>talkgroups</code>, <code>sites</code>, <code>modulation=c4fm|cqpsk</code>, <code>skip_encrypted</code>.</p><table><thead><tr><th scope="col">System</th><th scope="col">Sites with control channels</th><th scope="col">Playlist</th></tr></thead><tbody>"#,
        openradio_sdrtrunk::VERIFIED_AGAINST
    );
    for s in &st.systems {
        let n = s
            .sites
            .iter()
            .filter(|x| !x.control_channels.is_empty())
            .count();
        let link = if n == 0 {
            "not available yet".to_string()
        } else {
            format!(
                r#"<a href="/api/v1/systems/{}/sdrtrunk.xml" rel="nofollow">Download XML</a>"#,
                s.slug
            )
        };
        let _ = write!(
            body,
            r#"<tr><td><a href="{}">{}</a></td><td>{n}</td><td>{link}</td></tr>"#,
            Store::system_path(s),
            esc(&s.name)
        );
    }
    body.push_str("</tbody></table>");
    render(
        &st,
        Page {
            title: "SDRTrunk playlist builder".into(),
            desc: "Generate validated SDRTrunk v4 playlists from verified Open-Radio Network system data."
                .into(),
            path: "/tools/sdrtrunk/".into(),
            crumbs: vec![
                home_crumb(),
                (
                    "SDRTrunk playlist builder".into(),
                    "/tools/sdrtrunk/".into(),
                ),
            ],
            index: true,
            body,
            ld: vec![
                json!({"@type": "SoftwareApplication", "name": "Open-Radio Network SDRTrunk playlist builder", "applicationCategory": "UtilitiesApplication", "operatingSystem": "Web", "isAccessibleForFree": true, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}}),
            ],
            modified: None,
        },
    )
}

async fn api_docs(State(st): State<AppState>) -> Html<String> {
    let spec = crate::openapi();
    let mut body = String::from(
        r#"<p class="lede">The Open-Radio Network API is free, read-only and needs no key. Responses are JSON and include <code>meta.attribution</code> for every source they contain. Machine-readable specification: <a href="/api/v1/openapi.json">openapi.json</a>.</p><table><thead><tr><th scope="col">Endpoint</th><th scope="col">Description</th></tr></thead><tbody>"#,
    );
    for (path, op) in spec["paths"].as_object().unwrap() {
        let _ = write!(
            body,
            "<tr><td><code>GET /api/v1{}</code></td><td>{}</td></tr>",
            esc(path),
            esc(op["get"]["summary"].as_str().unwrap_or(""))
        );
    }
    body.push_str("</tbody></table>");
    render(&st, Page { title: "Open-Radio Network API".into(), desc: "Free public API for radio systems, talkgroups and frequencies, with attribution metadata.".into(), path: "/api/docs/".into(),
        crumbs: vec![home_crumb(), ("API".into(), "/api/docs/".into())], index: true, body,
        ld: vec![json!({"@type": "TechArticle", "headline": "Open-Radio Network API", "author": {"@id": format!("{}/#publisher", st.base_url)}})], modified: None })
}

async fn sources(State(st): State<AppState>) -> Html<String> {
    let mut body = String::from(
        r#"<p class="lede">Every Open-Radio Network record names its source. This registry lists each source, how it is acquired, and whether its data may be published. Sources whose terms do not permit reuse are listed for transparency, but their data is never served.</p><table><thead><tr><th scope="col">Source</th><th scope="col">Class</th><th scope="col">License</th><th scope="col">Published</th><th scope="col">Last policy review</th></tr></thead><tbody>"#,
    );
    for s in st.registry.sources.values() {
        let class = serde_json::to_value(s.class)
            .unwrap()
            .as_str()
            .unwrap_or("")
            .replace('_', " ");
        let public = if s.publicly_exposable(&st.today) {
            r#"<span class="badge ok">yes</span>"#
        } else {
            r#"<span class="badge bad">no</span>"#
        };
        let _ = write!(
            body,
            "<tr><td>{}</td><td>{}</td><td>{}</td><td>{public}</td><td>{}</td></tr>",
            esc(&s.name),
            esc(&class),
            esc(s.license.as_deref().unwrap_or("—")),
            esc(&s.last_policy_review)
        );
    }
    body.push_str(r#"</tbody></table><p class="meta">Machine-readable: <a href="/api/v1/sources">/api/v1/sources</a>.</p>"#);
    render(
        &st,
        Page {
            title: "Data sources and licensing".into(),
            desc: "Where Open-Radio Network data comes from, and which sources may be published."
                .into(),
            path: "/about/sources/".into(),
            crumbs: vec![home_crumb(), ("Sources".into(), "/about/sources/".into())],
            index: true,
            body,
            ld: vec![],
            modified: None,
        },
    )
}

/// Design tokens: dense, console-style layout; WCAG AA contrast in both schemes.
const CSS: &str = r#"@font-face{font-family:"Orbitron";src:local("Orbitron"),url(/assets/fonts/orbitron.woff2) format("woff2");font-weight:400 900;font-display:swap}
@font-face{font-family:"Montserrat";src:local("Montserrat"),url(/assets/fonts/montserrat.woff2) format("woff2");font-weight:100 900;font-display:swap}
:root{color-scheme:dark;--midnight:#101A33;--cyan:#16C7E8;--blue:#2878E7;--violet:#7657D6;--mint:#49D6B0;--white:#F7FAFF;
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
.tagline{font:600 .78rem var(--font);letter-spacing:.42em;text-transform:uppercase;color:var(--muted);margin:.2rem 0 1rem}.tagline span{color:var(--violet);margin:0 .5em}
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
@media (prefers-reduced-motion:no-preference){a,.bar nav a{transition:color .15s}}"#;
