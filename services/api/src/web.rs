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
        json!({"@type": "Organization", "@id": format!("{base}/#publisher"), "name": PUBLISHER, "url": "https://github.com/foulfoxhacks", "sameAs": [REPO_URL]}),
        json!({"@type": "WebSite", "@id": format!("{base}/#website"), "url": format!("{base}/"), "name": "OpenRadio", "publisher": {"@id": format!("{base}/#publisher")}, "inLanguage": "en"}),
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
    Html(format!(
        r##"<!DOCTYPE html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>{t} · OpenRadio</title>
<meta name="description" content="{d}">
<link rel="canonical" href="{canonical}">{robots}
<meta name="author" content="{PUBLISHER}"><meta name="publisher" content="{PUBLISHER}">
<meta property="og:type" content="website"><meta property="og:site_name" content="OpenRadio"><meta property="og:title" content="{t}"><meta property="og:description" content="{d}"><meta property="og:url" content="{canonical}">
<meta name="twitter:card" content="summary"><meta name="twitter:title" content="{t}"><meta name="twitter:description" content="{d}">
<link rel="stylesheet" href="/assets/site.css"><link rel="alternate" type="text/plain" title="LLM summary" href="/llms.txt">
<script type="application/ld+json">{ld}</script></head>
<body><a class="skip" href="#main">Skip to content</a>
<header class="bar"><nav aria-label="Primary"><a class="brand" href="/">OpenRadio</a><a href="/countries/">Explore</a><a href="/systems/">Systems</a><a href="/tools/sdrtrunk/">Playlist Builder</a><a href="/api/docs/">API</a><a href="/about/sources/">Sources</a></nav></header>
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
    (StatusCode::NOT_FOUND, Html("<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Not found · OpenRadio</title><meta name=\"robots\" content=\"noindex\"></head><body><h1>Not found</h1><p><a href=\"/\">OpenRadio home</a></p></body></html>")).into_response()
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
        r#"<p class="lede">OpenRadio is a free, community-maintained directory of public radio systems, sites, frequencies and talkgroups, with an open API and SDRTrunk playlist tools. No subscription is required for reference data or the API.</p><h2>Explore by location</h2><ul class="cols">"#,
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
            desc: "Browse the OpenRadio directory by country.".into(),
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
        r#"<p class="lede">{name} has {n} counties in the OpenRadio inventory; {assessed} have been assessed so far. {ns} radio system record(s) are published for {name}. Unassessed counties are not claimed to have, or lack, any particular system.</p><h2>Radio systems in {name}</h2>"#,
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
        r#"<p class="lede">{} is in {}, {} (FIPS {}). OpenRadio assessment status: {}.</p>"#,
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
            desc: "Index of public radio systems in the OpenRadio directory.".into(),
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
        r#"<p class="lede">{name} is a {scope} {proto} radio system in {region}, operated by {op}. OpenRadio documents {ns} site(s) and {nt} talkgroup(s) for it. Verification status: {v}. Last updated: {m}. Live feeds: none authorized yet.</p>"#,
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
            desc: "Generate validated SDRTrunk v4 playlists from verified OpenRadio system data."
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
                json!({"@type": "SoftwareApplication", "name": "OpenRadio SDRTrunk playlist builder", "applicationCategory": "UtilitiesApplication", "operatingSystem": "Web", "isAccessibleForFree": true, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}}),
            ],
            modified: None,
        },
    )
}

async fn api_docs(State(st): State<AppState>) -> Html<String> {
    let spec = crate::openapi();
    let mut body = String::from(
        r#"<p class="lede">The OpenRadio API is free, read-only and needs no key. Responses are JSON and include <code>meta.attribution</code> for every source they contain. Machine-readable specification: <a href="/api/v1/openapi.json">openapi.json</a>.</p><table><thead><tr><th scope="col">Endpoint</th><th scope="col">Description</th></tr></thead><tbody>"#,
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
    render(&st, Page { title: "OpenRadio API".into(), desc: "Free public API for radio systems, talkgroups and frequencies, with attribution metadata.".into(), path: "/api/docs/".into(),
        crumbs: vec![home_crumb(), ("API".into(), "/api/docs/".into())], index: true, body,
        ld: vec![json!({"@type": "TechArticle", "headline": "OpenRadio API", "author": {"@id": format!("{}/#publisher", st.base_url)}})], modified: None })
}

async fn sources(State(st): State<AppState>) -> Html<String> {
    let mut body = String::from(
        r#"<p class="lede">Every OpenRadio record names its source. This registry lists each source, how it is acquired, and whether its data may be published. Sources whose terms do not permit reuse are listed for transparency, but their data is never served.</p><table><thead><tr><th scope="col">Source</th><th scope="col">Class</th><th scope="col">License</th><th scope="col">Published</th><th scope="col">Last policy review</th></tr></thead><tbody>"#,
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
            desc: "Where OpenRadio data comes from, and which sources may be published.".into(),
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
const CSS: &str = r#":root{--bg:#f6f8fa;--panel:#fff;--fg:#1f2328;--muted:#59636e;--line:#d1d9e0;--accent:#0b5cad;--ok-bg:#dafbe1;--ok-fg:#116329;--warn-bg:#fff8c5;--warn-fg:#6c4a00;--bad-bg:#ffebe9;--bad-fg:#a40e26;--neutral-bg:#eaeef2;--font:system-ui,-apple-system,"Segoe UI",sans-serif;--mono:ui-monospace,SFMono-Regular,Consolas,monospace}
@media (prefers-color-scheme:dark){:root{--bg:#0d1117;--panel:#151b23;--fg:#e6edf3;--muted:#9198a1;--line:#30363d;--accent:#4493f8;--ok-bg:#0f3d22;--ok-fg:#7ee2a0;--warn-bg:#3d2e00;--warn-fg:#f2cc60;--bad-bg:#4c1219;--bad-fg:#ffa198;--neutral-bg:#262c36}}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:15px/1.5 var(--font)}a{color:var(--accent)}a:focus-visible{outline:2px solid var(--accent);outline-offset:2px}
.skip{position:absolute;left:-999px}.skip:focus{left:8px;top:8px;background:var(--panel);padding:4px 8px}
.bar{background:var(--panel);border-bottom:1px solid var(--line);padding:.5rem 1rem}.bar nav{display:flex;flex-wrap:wrap;gap:1rem;max-width:80rem;margin:0 auto}.brand{font-weight:700}
.crumbs,main,footer{max-width:80rem;margin:0 auto;padding:0 1rem}.crumbs{font-size:.85rem;padding-top:.5rem}.crumbs a+a::before{content:"/";margin:0 .4rem;color:var(--muted)}
h1{font-size:1.6rem;margin:.75rem 0}h2{font-size:1.15rem;margin:1.5rem 0 .5rem;border-bottom:1px solid var(--line);padding-bottom:.25rem}.lede{font-size:1.05rem;max-width:60rem}.meta{color:var(--muted);font-size:.85rem}
table{border-collapse:collapse;width:100%;background:var(--panel);font-size:.9rem}th,td{border-bottom:1px solid var(--line);padding:.3rem .5rem;text-align:left;vertical-align:top}th{position:sticky;top:0;background:var(--panel);font-weight:600}td:first-child{white-space:nowrap}
.scroll{max-height:70vh;overflow:auto;border:1px solid var(--line)}.cols{columns:3 14rem}code{font-family:var(--mono);font-size:.85em}
.badge{display:inline-block;font-size:.75rem;padding:0 .45rem;border-radius:.6rem;background:var(--neutral-bg);white-space:nowrap}.ok{background:var(--ok-bg);color:var(--ok-fg)}.warn{background:var(--warn-bg);color:var(--warn-fg)}.bad{background:var(--bad-bg);color:var(--bad-fg)}
footer{margin-top:2rem;border-top:1px solid var(--line);color:var(--muted);font-size:.85rem}"#;
