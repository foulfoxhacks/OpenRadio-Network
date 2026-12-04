//! Server-rendered county coverage explorer and shareable comparison.
use super::{Page, badge, enc, esc, home_crumb, meter, render, stats};
use crate::coverage::{StatusFilter, counties};
use crate::{AppState, Store};
use axum::{
    extract::{Query, State},
    response::Html,
};
use openradio_types::County;
use serde::Deserialize;
use std::fmt::Write;

const PATH: &str = "/coverage/";
const COMPARE: &str = "/coverage/compare/";
const PAGE_SIZE: usize = 25;

#[derive(Default, Deserialize)]
pub(super) struct Explore {
    #[serde(default)]
    region: String,
    #[serde(default)]
    q: String,
    #[serde(default)]
    status: StatusFilter,
    #[serde(default)]
    offset: usize,
}

impl Explore {
    fn url(&self, path: &str, offset: usize) -> String {
        let mut params = Vec::new();
        if !self.region.is_empty() {
            params.push(format!("region={}", enc(&self.region)));
        }
        if !self.q.is_empty() {
            params.push(format!("q={}", enc(&self.q)));
        }
        if self.status != StatusFilter::All {
            params.push(format!("status={}", self.status.key()));
        }
        if offset > 0 {
            params.push(format!("offset={offset}"));
        }
        if path.starts_with("/api/") {
            params.push(format!("limit={PAGE_SIZE}"));
        }
        if params.is_empty() {
            path.into()
        } else {
            format!("{path}?{}", params.join("&"))
        }
    }
}

fn selected(test: bool) -> &'static str {
    if test { " selected" } else { "" }
}

fn county_key(k: &County) -> String {
    format!("{}/{}", k.region, k.slug)
}

fn county_name(st: &Store, k: &County) -> String {
    let region = st
        .region(&k.region)
        .map_or(k.region.as_str(), |(_, r)| r.name.as_str());
    format!("{}, {region}", k.display_name())
}

pub(super) async fn explore(
    State(st): State<AppState>,
    Query(mut query): Query<Explore>,
) -> Html<String> {
    query.q = query.q.trim().chars().take(80).collect();
    let rows = counties(
        &st,
        (!query.region.is_empty()).then_some(query.region.as_str()),
        Some(&query.q),
        query.status,
    );
    // Clamp stale offsets after data changes, normalizing to a page boundary.
    let offset = query.offset.min(rows.len().saturating_sub(1)) / PAGE_SIZE * PAGE_SIZE;
    let end = (offset + PAGE_SIZE).min(rows.len());
    let all = stats(&st, None);
    let mut body = format!(
        r#"<p class="lede">See where radio records have been documented and which county assessments still need evidence. The inventory starts with Ohio. Assessment tracks directory research, and reception depends on where and how you listen.</p>
<section class="coverage-summary" aria-label="Directory assessment progress"><div>{}</div><dl><div><dt>In progress</dt><dd>{}</dd></div><div><dt>Awaiting assessment</dt><dd>{}</dd></div></dl></section>
<div class="directory-actions"><a class="btn" href="{COMPARE}">Compare counties</a><a href="/about/sources/#assessment">How assessments work</a></div>
<h2 id="counties">County inventory</h2>
<form class="query-controls" action="{PATH}"><div class="query-field"><label for="county-query">County or FIPS code</label><input id="county-query" type="search" name="q" maxlength="80" value="{}" placeholder="e.g. Montgomery"></div>
<div class="query-field"><label for="coverage-region">Region</label><select id="coverage-region" name="region"><option value="">All regions</option>"#,
        meter(all.assessed, all.counties, "Counties assessed"),
        all.in_progress,
        all.counties - all.assessed - all.in_progress,
        esc(&query.q)
    );
    for country in &st.countries {
        for region in &country.regions {
            let _ = write!(
                body,
                r#"<option value="{}"{}>{}, {}</option>"#,
                esc(&region.code),
                selected(crate::region_matches(&region.code, &query.region)),
                esc(&region.name),
                esc(&country.name)
            );
        }
    }
    body.push_str(r#"</select></div><div class="query-field"><label for="coverage-status">Assessment</label><select id="coverage-status" name="status">"#);
    for (status, key, name) in StatusFilter::OPTIONS {
        let _ = write!(
            body,
            r#"<option value="{key}"{}>{name}</option>"#,
            selected(status == query.status)
        );
    }
    let _ = write!(
        body,
        r#"</select></div><button class="btn">Apply filters</button><a href="{PATH}#counties">Reset</a></form>"#
    );
    if rows.is_empty() {
        body.push_str("<p>No counties match these filters.</p>");
    } else {
        let _ = write!(
            body,
            r#"<div class="table-toolbar"><p>Showing {}–{} of {} counties</p><a href="{}">View results as JSON</a></div>
<div class="scroll" tabindex="0" role="region" aria-label="County inventory results"><table><thead><tr><th scope="col">County</th><th scope="col">FIPS</th><th scope="col">Assessment</th><th scope="col">Statewide system</th><th scope="col">Independent systems</th><th scope="col">Documented systems</th></tr></thead><tbody>"#,
            offset + 1,
            end,
            rows.len(),
            esc(&query.url("/api/v1/coverage", offset))
        );
        for k in &rows[offset..end] {
            let a = &k.assessment;
            let _ = write!(
                body,
                r#"<tr><th scope="row"><a href="{}">{}</a></th><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
                esc(&st.county_path(k)),
                esc(&county_name(&st, k)),
                esc(&k.fips),
                badge(a.status),
                badge(a.statewide_system_presence),
                badge(a.independent_systems),
                st.systems_in_county(k).count()
            );
        }
        body.push_str("</tbody></table></div>");
        if offset > 0 || end < rows.len() {
            body.push_str(r#"<nav class="pager" aria-label="County results pages">"#);
            if offset > 0 {
                let _ = write!(
                    body,
                    r#"<a href="{}#counties">← Previous counties</a>"#,
                    esc(&query.url(PATH, offset - PAGE_SIZE))
                );
            }
            if end < rows.len() {
                let _ = write!(
                    body,
                    r#"<a href="{}#counties">Next counties →</a>"#,
                    esc(&query.url(PATH, end))
                );
            }
            body.push_str("</nav>");
        }
    }
    body.push_str(r#"<p class="meta">County names and FIPS codes in the Ohio pilot come from the <a href="/api/v1/sources/census-tiger">U.S. Census Bureau</a>. Documented systems count directory records tied to a county. See the county page for record details.</p>"#);
    render(&st, Page {
        title: "Radio coverage explorer".into(),
        desc: "Track radio directory assessments, find gaps in county records and compare documented systems using Open-Radio Network’s source-backed inventory.".into(),
        path: PATH.into(), crumbs: vec![home_crumb(), ("Coverage".into(), PATH.into())],
        index: query.region.is_empty() && query.q.is_empty() && query.status == StatusFilter::All && query.offset == 0,
        body, ld: vec![], modified: None,
    })
}

#[derive(Deserialize)]
pub(super) struct Compare {
    left: Option<String>,
    right: Option<String>,
}

pub(super) async fn compare(
    State(st): State<AppState>,
    Query(query): Query<Compare>,
) -> Html<String> {
    let rows = counties(&st, None, None, StatusFilter::All);
    let mut body = String::from(
        r#"<p class="lede">Compare assessments and documented radio systems for two counties. Copy the results URL to share the comparison.</p>"#,
    );
    let lookup = |value: &str| {
        let (region, slug) = value.split_once('/')?;
        rows.iter()
            .copied()
            .find(|k| k.region == region && k.slug == slug)
    };
    let left = query.left.as_deref().and_then(lookup);
    let right = query.right.as_deref().and_then(lookup);
    if rows.len() < 2 {
        body.push_str(
            "<p>Comparison becomes available when the directory has at least two counties.</p>",
        );
    } else {
        let _ = write!(body, r#"<form class="query-controls" action="{COMPARE}">"#);
        for (id, name, current) in [
            ("left", "First county", left),
            ("right", "Second county", right),
        ] {
            let _ = write!(
                body,
                r#"<div class="query-field"><label for="county-{id}">{name}</label><select id="county-{id}" name="{id}" required><option value="">Choose a county</option>"#
            );
            for k in &rows {
                let _ = write!(
                    body,
                    r#"<option value="{}"{}>{}</option>"#,
                    esc(&county_key(k)),
                    selected(current.is_some_and(|c| c.region == k.region && c.slug == k.slug)),
                    esc(&county_name(&st, k))
                );
            }
            body.push_str("</select></div>");
        }
        body.push_str(r#"<button class="btn">Compare</button></form>"#);
        match (left, right) {
            (Some(a), Some(b)) if county_key(a) != county_key(b) => {
                body.push_str(&comparison_table(&st, a, b));
            }
            _ if query.right.is_some() || (query.left.is_some() && left.is_none()) => {
                body.push_str(r#"<p class="notice">Choose two different counties from the inventory to compare.</p>"#);
            }
            _ => {}
        }
    }
    let _ = write!(
        body,
        r#"<p><a href="{PATH}">Back to the coverage explorer</a></p>"#
    );
    render(&st, Page {
        title: "Compare county radio records".into(),
        desc: "Compare two counties’ radio directory assessments, evidence gaps and documented radio systems side by side.".into(),
        path: COMPARE.into(),
        crumbs: vec![home_crumb(), ("Coverage".into(), PATH.into()), ("Compare counties".into(), COMPARE.into())],
        index: false, body, ld: vec![], modified: None,
    })
}

fn comparison_table(st: &Store, left: &County, right: &County) -> String {
    let mut body = String::from(
        r#"<h2>Comparison results</h2><div class="scroll" tabindex="0" role="region" aria-label="County comparison"><table><thead><tr><th scope="col">Directory record</th>"#,
    );
    for k in [left, right] {
        let _ = write!(
            body,
            r#"<th scope="col"><a href="{}">{}</a></th>"#,
            esc(&st.county_path(k)),
            esc(&county_name(st, k))
        );
    }
    body.push_str("</tr></thead><tbody>");
    let facts = |k: &County| {
        let a = &k.assessment;
        [
            esc(&k.fips),
            badge(a.status),
            badge(a.statewide_system_presence),
            badge(a.independent_systems),
            esc(a.assessed_at.as_deref().unwrap_or("No date recorded")),
            documented_systems(st, k),
        ]
    };
    for ((name, a), b) in [
        "FIPS code",
        "Assessment",
        "Statewide system",
        "Independent systems",
        "Last assessed",
        "Documented systems",
    ]
    .into_iter()
    .zip(facts(left))
    .zip(facts(right))
    {
        let _ = write!(
            body,
            r#"<tr><th scope="row">{name}</th><td>{a}</td><td>{b}</td></tr>"#
        );
    }
    body.push_str(r#"</tbody></table></div><p class="meta">Unknown means the directory lacks enough evidence to describe system presence. Each linked system record includes its sources.</p>"#);
    body
}

fn documented_systems(st: &Store, k: &County) -> String {
    let mut list = String::new();
    for system in st.systems_in_county(k) {
        let _ = write!(
            list,
            r#"<li><a href="{}">{}</a></li>"#,
            esc(&Store::system_path(system)),
            esc(&system.name)
        );
    }
    if list.is_empty() {
        "None documented".into()
    } else {
        format!("<ul>{list}</ul>")
    }
}
