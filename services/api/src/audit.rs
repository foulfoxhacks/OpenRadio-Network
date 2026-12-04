//! Release-blocking SEO/AEO/GEO audit. Crawls the application in-process (no network), starting
//! from `/`, the sitemap index and `eligible_urls`, and reports findings. Any `Block` finding fails CI.
//! This checks technical readiness only; it cannot and does not claim anything about ranking or indexing.
use axum::{Router, body::Body, http::Request};
use http_body_util::BodyExt;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use tower::ServiceExt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Block,
    Warn,
}

#[derive(Debug, Clone, Serialize)]
pub struct Finding {
    pub severity: Severity,
    pub rule: &'static str,
    pub url: String,
    pub detail: String,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub pages_crawled: usize,
    pub html_pages: usize,
    pub indexable_pages: usize,
    pub sitemap_urls: usize,
    pub links_checked: usize,
    /// URLs skipped because their template family already reached its sample size.
    pub sampled_out: usize,
    pub findings: Vec<Finding>,
}

/// Template families with thousands of near-identical URLs are sampled so the audit stays fast as
/// coverage grows nationwide; every other page is crawled in full.
fn sample_cap(path: &str) -> Option<(&'static str, usize)> {
    [
        ("/api/", 1_000),
        ("/licenses/", 3_000),
        ("/countries/", 6_000),
    ]
    .into_iter()
    .find(|(p, _)| path.starts_with(p))
}
impl Report {
    pub fn blockers(&self) -> usize {
        self.findings
            .iter()
            .filter(|f| f.severity == Severity::Block)
            .count()
    }
    pub fn to_markdown(&self) -> String {
        let mut s = format!(
            "# SEO / AEO / GEO audit\n\n| Metric | Value |\n|---|---|\n| URLs fetched | {} |\n| HTML pages | {} |\n| Indexable pages | {} |\n| Sitemap URLs | {} |\n| Links checked | {} |\n| Sampled out | {} |\n| Blocking findings | {} |\n| Warnings | {} |\n\n",
            self.pages_crawled,
            self.html_pages,
            self.indexable_pages,
            self.sitemap_urls,
            self.links_checked,
            self.sampled_out,
            self.blockers(),
            self.findings.len() - self.blockers()
        );
        if self.findings.is_empty() {
            s.push_str("No findings.\n")
        } else {
            s.push_str("| Severity | Rule | URL | Detail |\n|---|---|---|---|\n");
            for f in &self.findings {
                s.push_str(&format!(
                    "| {:?} | {} | `{}` | {} |\n",
                    f.severity,
                    f.rule,
                    f.url,
                    f.detail.replace('|', "\\|")
                ))
            }
        }
        s
    }
}

struct Fetched {
    status: u16,
    content_type: String,
    body: String,
}

async fn fetch(app: &Router, path: &str) -> Fetched {
    let res = app
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status().as_u16();
    let content_type = res
        .headers()
        .get("content-type")
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string();
    let bytes = res
        .into_body()
        .collect()
        .await
        .map(|b| b.to_bytes().to_vec())
        .unwrap_or_default();
    Fetched {
        status,
        content_type,
        body: String::from_utf8_lossy(&bytes).into_owned(),
    }
}

fn attr_after<'a>(html: &'a str, needle: &str) -> Option<&'a str> {
    let i = html.find(needle)? + needle.len();
    let rest = &html[i..];
    Some(&rest[..rest.find('"')?])
}
fn between<'a>(s: &'a str, a: &str, b: &str) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut rest = s;
    while let Some(i) = rest.find(a) {
        rest = &rest[i + a.len()..];
        let Some(j) = rest.find(b) else { break };
        out.push(&rest[..j]);
        rest = &rest[j..];
    }
    out
}
fn unescape(s: &str) -> String {
    s.replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
}

/// Run the audit. `base_url` must match the store's base URL (used in canonical/sitemap URLs).
pub async fn run(app: Router, base_url: &str, eligible: &[String]) -> Report {
    let mut r = Report::default();
    let add = |r: &mut Report, severity, rule, url: &str, detail: String| {
        r.findings.push(Finding {
            severity,
            rule,
            url: url.into(),
            detail,
        })
    };
    let local = |u: &str| {
        u.strip_prefix(base_url).map(|p| {
            if p.is_empty() {
                "/".to_string()
            } else {
                p.to_string()
            }
        })
    };

    // robots.txt
    let robots = fetch(&app, "/robots.txt").await;
    let disallow: Vec<String> = robots
        .body
        .lines()
        .filter_map(|l| l.strip_prefix("Disallow:"))
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty() && !v.contains('*'))
        .collect();
    if robots.status != 200 || !robots.body.contains("Sitemap:") {
        add(
            &mut r,
            Severity::Block,
            "robots",
            "/robots.txt",
            "missing or has no Sitemap line".into(),
        )
    }
    for f in ["/llms.txt", "/llms-full.txt"] {
        let x = fetch(&app, f).await;
        if x.status != 200 || x.body.trim().is_empty() {
            add(
                &mut r,
                Severity::Block,
                "llms-txt",
                f,
                format!("status {}", x.status),
            )
        }
    }

    // Sitemaps
    let mut in_sitemap: BTreeSet<String> = BTreeSet::new();
    let idx = fetch(&app, "/sitemap.xml").await;
    if idx.status != 200 || !idx.body.contains("<sitemapindex") {
        add(
            &mut r,
            Severity::Block,
            "sitemap",
            "/sitemap.xml",
            "sitemap index missing".into(),
        )
    }
    for loc in between(&idx.body, "<loc>", "</loc>") {
        let Some(p) = local(&unescape(loc)) else {
            add(
                &mut r,
                Severity::Block,
                "sitemap",
                loc,
                "sitemap on foreign origin".into(),
            );
            continue;
        };
        let sm = fetch(&app, &p).await;
        if sm.status != 200 || !sm.body.contains("<urlset") {
            add(
                &mut r,
                Severity::Block,
                "sitemap",
                &p,
                format!("child sitemap status {}", sm.status),
            );
            continue;
        }
        for u in between(&sm.body, "<loc>", "</loc>") {
            match local(&unescape(u)) {
                Some(p) => {
                    if !in_sitemap.insert(p.clone()) {
                        add(
                            &mut r,
                            Severity::Block,
                            "sitemap-duplicate",
                            &p,
                            "listed more than once".into(),
                        )
                    }
                }
                None => add(
                    &mut r,
                    Severity::Block,
                    "sitemap",
                    u,
                    "URL on foreign origin".into(),
                ),
            }
        }
    }
    r.sitemap_urls = in_sitemap.len();
    for e in eligible {
        if !in_sitemap.contains(e) {
            add(
                &mut r,
                Severity::Block,
                "sitemap-missing",
                e,
                "eligible page not in sitemap".into(),
            )
        }
    }
    for p in &in_sitemap {
        if disallow.iter().any(|d| p.starts_with(d.as_str())) {
            add(
                &mut r,
                Severity::Block,
                "robots-blocks-indexable",
                p,
                "Disallowed in robots.txt".into(),
            )
        }
    }

    // Crawl
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut queue: VecDeque<String> = std::iter::once("/".to_string())
        .chain(in_sitemap.iter().cloned())
        .filter(|p| seen.insert(p.clone()))
        .collect();
    let mut linked_from: BTreeMap<String, String> = BTreeMap::new();
    let (mut titles, mut canonicals): (BTreeMap<String, String>, BTreeMap<String, String>) =
        Default::default();
    let mut per_family: BTreeMap<&str, usize> = BTreeMap::new();
    while let Some(path) = queue.pop_front() {
        if let Some((fam, cap)) = sample_cap(&path) {
            let n = per_family.entry(fam).or_default();
            if *n >= cap {
                r.sampled_out += 1;
                continue;
            }
            *n += 1;
        }
        if r.pages_crawled >= 20_000 {
            add(
                &mut r,
                Severity::Warn,
                "crawl-limit",
                &path,
                "crawl limit reached".into(),
            );
            break;
        }
        let page = fetch(&app, &path).await;
        r.pages_crawled += 1;
        if page.status >= 400 {
            let from = linked_from
                .get(&path)
                .cloned()
                .unwrap_or_else(|| "sitemap".into());
            add(
                &mut r,
                Severity::Block,
                "broken-link",
                &path,
                format!("HTTP {} (linked from {from})", page.status),
            );
            continue;
        }
        if !page.content_type.starts_with("text/html") {
            continue;
        }
        r.html_pages += 1;
        let h = &page.body;
        let noindex = h.contains(r#"<meta name="robots" content="noindex"#);
        if !noindex {
            r.indexable_pages += 1
        }
        if !h.contains("<html lang=\"") {
            add(
                &mut r,
                Severity::Block,
                "lang",
                &path,
                "missing <html lang>".into(),
            )
        }
        match between(h, "<title>", "</title>").first() {
            Some(t) if !t.trim().is_empty() => {
                if !noindex && let Some(prev) = titles.insert(t.to_string(), path.clone()) {
                    add(
                        &mut r,
                        Severity::Block,
                        "duplicate-title",
                        &path,
                        format!("same title as {prev}"),
                    )
                }
            }
            _ => add(
                &mut r,
                Severity::Block,
                "title",
                &path,
                "missing <title>".into(),
            ),
        }
        if attr_after(h, r#"<meta name="description" content=""#)
            .is_none_or(|d| d.trim().len() < 20)
        {
            add(
                &mut r,
                Severity::Block,
                "description",
                &path,
                "missing or too short meta description".into(),
            )
        }
        match attr_after(h, r#"<link rel="canonical" href=""#).map(unescape) {
            None => add(
                &mut r,
                Severity::Block,
                "canonical",
                &path,
                "missing canonical".into(),
            ),
            Some(c) => {
                let bare = path.split(['?', '#']).next().unwrap_or(&path);
                if !noindex && local(&c).as_deref() != Some(bare) {
                    add(
                        &mut r,
                        Severity::Block,
                        "canonical-mismatch",
                        &path,
                        format!("canonical is {c}"),
                    )
                }
                if !noindex && let Some(prev) = canonicals.insert(c.clone(), path.clone()) {
                    add(
                        &mut r,
                        Severity::Block,
                        "duplicate-canonical",
                        &path,
                        format!("same canonical as {prev}"),
                    )
                }
            }
        }
        if h.matches("<h1").count() != 1 {
            add(
                &mut r,
                Severity::Block,
                "h1",
                &path,
                format!("{} <h1> elements", h.matches("<h1").count()),
            )
        }
        for ld in between(h, r#"<script type="application/ld+json">"#, "</script>") {
            match serde_json::from_str::<serde_json::Value>(ld) {
                Ok(v) if v.get("@context").is_some() => {}
                Ok(_) => add(
                    &mut r,
                    Severity::Block,
                    "structured-data",
                    &path,
                    "JSON-LD has no @context".into(),
                ),
                Err(e) => add(
                    &mut r,
                    Severity::Block,
                    "structured-data",
                    &path,
                    format!("invalid JSON-LD: {e}"),
                ),
            }
        }
        for img in between(h, "<img", ">") {
            if !img.contains("alt=\"") {
                add(
                    &mut r,
                    Severity::Block,
                    "img-alt",
                    &path,
                    "image without alt text".into(),
                )
            }
        }
        if path.starts_with("/systems/")
            && path.len() > "/systems/".len()
            && !h.contains(">Sources</h2>")
        {
            add(
                &mut r,
                Severity::Block,
                "attribution",
                &path,
                "sourced record page has no Sources section".into(),
            )
        }
        if noindex && in_sitemap.contains(&path) {
            add(
                &mut r,
                Severity::Block,
                "sitemap-noindex",
                &path,
                "noindex page is listed in sitemap".into(),
            )
        }
        if !noindex && !in_sitemap.contains(&path) {
            add(
                &mut r,
                Severity::Block,
                "sitemap-missing",
                &path,
                "indexable page not in sitemap".into(),
            )
        }
        for href in between(h, "href=\"", "\"") {
            let href = unescape(href);
            let target = match local(&href) {
                Some(p) => p,
                None if href.starts_with('/') && !href.starts_with("//") => href.clone(),
                None => continue,
            };
            let target = target.split('#').next().unwrap_or("").to_string();
            if target.is_empty() {
                continue;
            }
            r.links_checked += 1;
            if seen.insert(target.clone()) {
                linked_from.insert(target.clone(), path.clone());
                queue.push_back(target)
            }
        }
    }
    r.findings
        .sort_by(|a, b| (a.severity, a.rule, &a.url).cmp(&(b.severity, b.rule, &b.url)));
    r
}
