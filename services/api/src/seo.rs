//! Discoverability resources: sitemap index split by content type, branded XSL presentation,
//! robots.txt, llms.txt and llms-full.txt. `eligible_urls` is the single source of truth for what
//! is indexable; the sitemap and the SEO audit both use it.
use crate::{AppState, PUBLISHER, REPO_URL, Store, web::esc};
use axum::{
    Router,
    extract::{Path, State},
    http::header,
    response::{IntoResponse, Response},
    routing::get,
};
use openradio_types::last_modified;
use std::fmt::Write;

/// IndexNow key (public by design: engines fetch `/<key>.txt` to confirm ownership of submissions).
pub const INDEXNOW_KEY: &str = "17b1c8c9b0bf32b6ca26aeca6a8fbd54";

/// IndexNow submission body for every indexable URL (POST to https://api.indexnow.org/indexnow).
pub fn indexnow_payload(st: &Store) -> serde_json::Value {
    let host = st.base_url.split("://").nth(1).unwrap_or(&st.base_url);
    serde_json::json!({
        "host": host,
        "key": INDEXNOW_KEY,
        "keyLocation": format!("{}/{INDEXNOW_KEY}.txt", st.base_url),
        "urlList": eligible_urls(st).into_iter().map(|e| format!("{}{}", st.base_url, e.path)).collect::<Vec<_>>(),
    })
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route(
            &format!("/{INDEXNOW_KEY}.txt"),
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/plain; charset=utf-8")],
                    INDEXNOW_KEY,
                )
            }),
        )
        .route("/robots.txt", get(robots))
        .route("/sitemap.xml", get(sitemap_index))
        .route("/sitemaps/{file}", get(sitemap))
        .route(
            "/sitemap.xsl",
            get(|| async { ([(header::CONTENT_TYPE, "text/xsl; charset=utf-8")], XSL) }),
        )
        .route("/llms.txt", get(llms))
        .route("/llms-full.txt", get(llms_full))
}

#[derive(Debug, Clone, PartialEq)]
pub struct Eligible {
    pub group: &'static str,
    pub path: String,
    pub lastmod: Option<String>,
}

/// Every indexable public URL, grouped by sitemap.
pub fn eligible_urls(st: &Store) -> Vec<Eligible> {
    let e = |group, path: String, lastmod: Option<String>| Eligible {
        group,
        path,
        lastmod,
    };
    let mut v: Vec<Eligible> = [
        "/",
        "/countries/",
        "/coverage/",
        "/systems/",
        crate::web::listen::PATH,
        "/tools/sdrtrunk/",
        crate::web::playlist_check::PATH,
        "/api/docs/",
        "/about/sources/",
    ]
    .iter()
    .map(|p| e("pages", p.to_string(), None))
    .collect();
    for c in &st.countries {
        v.push(e("regions", Store::country_path(c), None));
        for r in &c.regions {
            v.push(e("regions", Store::region_path(c, r), None))
        }
    }
    for k in st.counties.iter().filter(|k| st.county_indexable(k)) {
        v.push(e(
            "regions",
            st.county_path(k),
            k.assessment.assessed_at.clone(),
        ))
    }
    for s in st.systems.iter().filter(|s| Store::system_indexable(s)) {
        v.push(e(
            "systems",
            Store::system_path(s),
            last_modified(&s.provenance).map(String::from),
        ))
    }
    v
}
pub const GROUPS: [&str; 3] = ["pages", "regions", "systems"];

fn xml(body: String) -> Response {
    (
        [(header::CONTENT_TYPE, "application/xml; charset=utf-8")],
        body,
    )
        .into_response()
}
const HEAD: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<?xml-stylesheet type=\"text/xsl\" href=\"/sitemap.xsl\"?>\n";

async fn sitemap_index(State(st): State<AppState>) -> Response {
    let urls = eligible_urls(&st);
    let mut x =
        format!("{HEAD}<sitemapindex xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for g in GROUPS {
        let in_group: Vec<_> = urls.iter().filter(|u| u.group == g).collect();
        if in_group.is_empty() {
            continue;
        }
        let _ = write!(
            x,
            "  <sitemap><loc>{}/sitemaps/{g}.xml</loc>",
            esc(&st.base_url)
        );
        if let Some(m) = in_group.iter().filter_map(|u| u.lastmod.as_deref()).max() {
            let _ = write!(x, "<lastmod>{m}</lastmod>");
        }
        x.push_str("</sitemap>\n");
    }
    // One licence sitemap per region; each lists that region's callsign pages.
    for r in st.lic.regions() {
        let _ = writeln!(
            x,
            "  <sitemap><loc>{}/sitemaps/licenses-{}.xml</loc><lastmod>{}</lastmod></sitemap>",
            esc(&st.base_url),
            r.to_lowercase(),
            esc(&st.lic.summary.as_of)
        );
    }
    x.push_str("</sitemapindex>\n");
    xml(x)
}

async fn sitemap(State(st): State<AppState>, Path(file): Path<String>) -> Response {
    if let Some(r) = file
        .strip_prefix("licenses-")
        .and_then(|f| f.strip_suffix(".xml"))
    {
        let region = r.to_uppercase();
        if !st.lic.regions().contains(region.as_str()) {
            return crate::web::missing();
        }
        let mut x = format!(
            "{HEAD}<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">
"
        );
        for cs in st.lic.callsigns(&region).await {
            let _ = writeln!(
                x,
                "  <url><loc>{}{}</loc><lastmod>{}</lastmod></url>",
                esc(&st.base_url),
                esc(&Store::license_path(&cs)),
                esc(&st.lic.summary.as_of)
            );
        }
        x.push_str(
            "</urlset>
",
        );
        return xml(x);
    }
    let Some(g) = file
        .strip_suffix(".xml")
        .and_then(|g| GROUPS.iter().find(|x| **x == g))
    else {
        return crate::web::missing();
    };
    let mut x = format!("{HEAD}<urlset xmlns=\"http://www.sitemaps.org/schemas/sitemap/0.9\">\n");
    for u in eligible_urls(&st).into_iter().filter(|u| u.group == *g) {
        let _ = write!(x, "  <url><loc>{}{}</loc>", esc(&st.base_url), esc(&u.path));
        if let Some(m) = &u.lastmod {
            let _ = write!(x, "<lastmod>{m}</lastmod>");
        }
        x.push_str("</url>\n");
    }
    x.push_str("</urlset>\n");
    xml(x)
}

async fn robots(State(st): State<AppState>) -> impl IntoResponse {
    // Deliberate policy: all crawlers, including AI search crawlers, may read public pages and the API.
    // Generated playlist downloads are excluded because they duplicate system pages.
    format!(
        "# Open-Radio Network crawler policy (published by {PUBLISHER})\nUser-agent: *\nAllow: /\nDisallow: /api/v1/systems/*/sdrtrunk.xml\nDisallow: /api/v1/playlists/\n\nSitemap: {}/sitemap.xml\n",
        st.base_url
    )
}

async fn llms(State(st): State<AppState>) -> impl IntoResponse {
    let b = &st.base_url;
    let mut t = format!(
        "# Open-Radio Network\n\n> Free, community-maintained directory of public radio systems, sites, frequencies and talkgroups, with a free read-only API and SDRTrunk playlist tools. Published by {PUBLISHER}. Every record carries its source and verification status.\n\n\
Coverage starts with an Ohio (US) pilot. Records come only from openly reusable public sources, licensed sources and verified community contributions; restricted third-party directories are not copied. Unverified records are labeled as such.\n\n## Directory\n\n"
    );
    let _ = writeln!(
        t,
        "- [Radio coverage explorer]({b}/coverage/): county assessment progress and documented systems."
    );
    for u in eligible_urls(&st)
        .iter()
        .filter(|u| u.group == "regions" || u.group == "systems")
    {
        let _ = writeln!(t, "- [{b}{}]({b}{})", u.path, u.path);
    }
    let _ = write!(
        t,
        "- [FCC licence pages]({b}/sitemap.xml): one page per public-safety callsign, from the FCC ULS weekly file, in per-state licence sitemaps\n\n## Developers\n\n- [API documentation]({b}/api/docs/): free, no key, JSON with attribution metadata\n- [OpenAPI specification]({b}/api/v1/openapi.json)\n- [SDRTrunk playlist builder]({b}/tools/sdrtrunk/)\n- [SDRTrunk playlist checker]({b}{checker})\n- [Source code]({REPO_URL})\n\n## Data provenance\n\n- [Source registry]({b}/about/sources/): which sources are used and which may be published\n\n## Optional\n\n- [Full text summary]({b}/llms-full.txt)\n",
        checker = crate::web::playlist_check::PATH
    );
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t)
}

async fn llms_full(State(st): State<AppState>) -> impl IntoResponse {
    let b = &st.base_url;
    let mut t = format!(
        "# Open-Radio Network — full reference summary\n\nPublisher: {PUBLISHER}. Data as of {}. This file summarizes the facts shown on Open-Radio Network's public pages; each section links its canonical page.\n\n",
        st.today
    );
    for c in &st.countries {
        for r in &c.regions {
            let ks: Vec<_> = st.counties.iter().filter(|k| k.region == r.code).collect();
            let assessed = ks
                .iter()
                .filter(|k| k.assessment.status == openradio_types::AssessmentStatus::Assessed)
                .count();
            let _ = write!(
                t,
                "## {}, {}\n\nCanonical: {b}{}\nCounties in inventory: {}. Assessed: {assessed}. Unassessed counties are not claimed to have or lack any system.\n\n",
                r.name,
                c.name,
                Store::region_path(c, r),
                ks.len()
            );
        }
    }
    for s in &st.systems {
        let region = st
            .region(&s.region)
            .map(|(_, r)| r.name.clone())
            .unwrap_or_default();
        let _ = write!(
            t,
            "## {}\n\nCanonical: {b}{}\nRegion: {region}. Scope: {}. Protocol: {}. Operator: {}. Verification: {}. Sites documented: {}. Talkgroups documented: {}. Last updated: {}.\n",
            s.name,
            Store::system_path(s),
            s.scope,
            s.protocol.label(),
            s.operator.as_deref().unwrap_or("not recorded"),
            s.verification.label(),
            s.sites.len(),
            s.talkgroups.len(),
            last_modified(&s.provenance).unwrap_or("unknown")
        );
        if let Some(d) = &s.description {
            let _ = writeln!(t, "{d}");
        }
        for p in &s.provenance {
            let _ = writeln!(
                t,
                "Source: {} (observed {}).",
                st.registry
                    .get(&p.source_id)
                    .map(|x| x.name.as_str())
                    .unwrap_or(&p.source_id),
                p.observed_at
            );
        }
        t.push('\n');
    }
    t.push_str("## API endpoints\n\n");
    for (path, op) in crate::openapi()["paths"].as_object().unwrap() {
        let _ = writeln!(
            t,
            "- GET {b}/api/v1{path} — {}",
            op["get"]["summary"].as_str().unwrap_or("")
        );
    }
    t.push_str("\n## Sources\n\n");
    for s in st.registry.sources.values() {
        let _ = writeln!(
            t,
            "- {} — published: {}; license: {}",
            s.name,
            if s.publicly_exposable(&st.today) {
                "yes"
            } else {
                "no"
            },
            s.license.as_deref().unwrap_or("none on file")
        );
    }
    ([(header::CONTENT_TYPE, "text/plain; charset=utf-8")], t)
}

const XSL: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:s="http://www.sitemaps.org/schemas/sitemap/0.9">
<xsl:output method="html" encoding="UTF-8" indent="yes"/>
<xsl:template match="/">
<html lang="en"><head><meta charset="utf-8"/><title>Open-Radio Network sitemap</title><meta name="robots" content="noindex"/>
<style>body{font:15px/1.6 Montserrat,system-ui,sans-serif;margin:0;background:#0B1226;color:#F7FAFF}header{background:#101A33;border-bottom:1px solid #26355F;padding:1rem 1.5rem}
header strong{font-family:Orbitron,Montserrat,sans-serif;letter-spacing:.05em;color:#16C7E8}main{padding:1rem 1.5rem}table{border-collapse:collapse;width:100%;background:#121D3B}th,td{border-bottom:1px solid #26355F;padding:.4rem .6rem;text-align:left}th{color:#A7B3D1;font-size:.75rem;text-transform:uppercase;letter-spacing:.08em}a{color:#16C7E8}p{color:#A7B3D1}</style></head>
<body><header><strong>Open-Radio Network</strong> sitemap · published by FoulFoxHacks</header><main>
<xsl:choose>
<xsl:when test="s:sitemapindex"><p>Sitemap index: <xsl:value-of select="count(s:sitemapindex/s:sitemap)"/> sitemaps, split by content type.</p>
<table><tr><th>Sitemap</th><th>Last modified</th></tr><xsl:for-each select="s:sitemapindex/s:sitemap"><tr><td><a href="{s:loc}"><xsl:value-of select="s:loc"/></a></td><td><xsl:value-of select="s:lastmod"/></td></tr></xsl:for-each></table></xsl:when>
<xsl:otherwise><p><xsl:value-of select="count(s:urlset/s:url)"/> indexable URLs. Only pages with useful, sourced content are listed.</p>
<table><tr><th>URL</th><th>Last modified</th></tr><xsl:for-each select="s:urlset/s:url"><tr><td><a href="{s:loc}"><xsl:value-of select="s:loc"/></a></td><td><xsl:value-of select="s:lastmod"/></td></tr></xsl:for-each></table></xsl:otherwise>
</xsl:choose></main></body></html>
</xsl:template></xsl:stylesheet>
"#;
