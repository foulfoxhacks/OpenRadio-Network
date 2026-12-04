//! OpenRadio public API (read-only, no key required), server-rendered directory pages,
//! discoverability resources (sitemaps, llms.txt) and the release-blocking SEO audit.
pub mod audit;
mod coverage;
pub mod exports;
pub mod geo;
pub mod licenses;
pub mod seo;
pub mod sql;
pub mod store;
mod web;

use axum::{
    Json, Router,
    extract::{Path, Query, Request, State},
    http::{HeaderValue, StatusCode, header},
    middleware::{self, Next},
    response::{IntoResponse, Response},
    routing::get,
};
use openradio_sdrtrunk::{ControlChannel, Modulation, PlaylistSpec, TalkgroupAlias};
use openradio_types::{Provenance, RadioSystem, Site, Talkgroup};
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
pub use store::{Store, region_matches};

pub type AppState = Arc<Store>;
pub const PUBLISHER: &str = "FoulFoxHacks";
pub const REPO_URL: &str = "https://github.com/foulfoxhacks/OpenRadio-Network";

pub fn router(store: Store) -> Router {
    let api = Router::new()
        .route("/countries", get(countries))
        .route("/coverage", get(coverage::api))
        .route("/regions", get(regions))
        .route("/regions/{code}/children", get(children))
        .route("/states", get(regions))
        .route("/states/{code}/counties", get(children))
        .route("/systems", get(systems))
        .route("/systems/{id}", get(system))
        .route("/systems/{id}/sites", get(system_sites))
        .route("/systems/{id}/talkgroups", get(system_talkgroups))
        .route("/systems/{id}/sdrtrunk.xml", get(sdrtrunk_playlist))
        .route(
            "/systems/{id}/trunk-recorder-talkgroups.csv",
            get(trunk_recorder_talkgroups),
        )
        .route(
            "/systems/{id}/trunk-recorder.json",
            get(trunk_recorder_system),
        )
        .route(
            "/exports/counties/{region}/{county}/trunk-recorder.csv",
            get(county_trunk_recorder),
        )
        .route(
            "/exports/counties/{region}/{county}/sdrtrunk.xml",
            get(county_sdrtrunk),
        )
        .route("/playlists/sdrtrunk/{id}", get(sdrtrunk_playlist))
        .route("/sites", get(sites))
        .route("/talkgroups", get(talkgroups))
        .route("/frequencies", get(frequencies))
        .route("/agencies", get(agencies))
        .route("/feeds", get(feeds))
        .route("/feeds/{id}/status", get(|| async { not_found("feed") }))
        .route("/licenses", get(licenses))
        .route("/sources", get(sources))
        .route("/sources/{id}", get(source))
        .route("/openapi.json", get(|| async { Json(openapi()) }))
        .fallback(|| async { not_found("endpoint") });
    Router::new()
        .nest("/api/v1", api)
        .route("/healthz", get(|| async { "ok" }))
        .merge(web::routes())
        .merge(seo::routes())
        .layer(middleware::from_fn(security_headers))
        .with_state(Arc::new(store))
}

async fn security_headers(req: Request, next: Next) -> Response {
    let api = req.uri().path().starts_with("/api/");
    let playlist_check = req.uri().path() == web::playlist_check::PATH;
    let mut res = next.run(req).await;
    let h = res.headers_mut();
    h.insert(
        "x-content-type-options",
        HeaderValue::from_static("nosniff"),
    );
    h.insert(
        "referrer-policy",
        HeaderValue::from_static("strict-origin-when-cross-origin"),
    );
    // XML sitemaps load their same-origin XSL stylesheet; HTML pages need nothing beyond CSS.
    let xml = h
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().windows(3).any(|w| w == b"xml"));
    h.insert("content-security-policy", HeaderValue::from_static(if xml { "default-src 'self'; style-src 'self' 'unsafe-inline'; frame-ancestors 'none'" }
        else if playlist_check { "default-src 'none'; style-src 'self'; script-src 'self' 'wasm-unsafe-eval'; connect-src 'self'; font-src 'self'; img-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'" }
        else { "default-src 'none'; style-src 'self'; script-src 'self'; font-src 'self'; img-src 'self' data:; media-src https:; frame-ancestors 'none'; base-uri 'none'; form-action 'self'" }));
    if api {
        h.insert("access-control-allow-origin", HeaderValue::from_static("*"));
    }
    res
}

#[derive(Deserialize, Default)]
pub struct Filter {
    state: Option<String>,
    region: Option<String>,
    country: Option<String>,
    county: Option<String>,
    q: Option<String>,
    id: Option<u32>,
    mhz: Option<String>,
    limit: Option<usize>,
    offset: Option<usize>,
}
impl Filter {
    fn region(&self) -> Option<&str> {
        self.region.as_deref().or(self.state.as_deref())
    }
    fn region_ok(&self, code: &str) -> bool {
        self.region().is_none_or(|q| region_matches(code, q))
    }
    fn county_ok(&self, st: &Store, region: &str, county: Option<&str>) -> bool {
        self.county.as_deref().is_none_or(|q| {
            county.is_some_and(|c| st.county(region, c).is_some_and(|k| k.matches(q)))
        })
    }
}

pub const MAX_LIMIT: usize = 1000;

/// Licence records need a narrowing key at national scale: a county (with its region), an exact
/// callsign in `q`, or an exact frequency in `mhz`. Without one the result is empty.
async fn licenses(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let q = f.q.as_deref().map(|q| q.trim().to_uppercase());
    let mhz = f.mhz.as_deref().map(|m| {
        m.trim()
            .trim_end_matches('0')
            .trim_end_matches('.')
            .to_string()
    });
    let mut rows = Vec::new();
    let as_of = &st.lic.summary.as_of;
    let row = |k: &str, l: &store::License| {
        let (region, county) = k.split_once('/').unwrap_or(("", ""));
        let fips = st.county(region, county).map(|c| c.fips.clone());
        json!({"region": region, "county": county, "fips": fips, "as_of": as_of, "license": l})
    };
    let counties: Vec<&openradio_types::County> = match &f.county {
        Some(_) => st
            .counties
            .iter()
            .filter(|c| f.region_ok(&c.region) && f.county_ok(&st, &c.region, Some(&c.slug)))
            .collect(),
        None => vec![],
    };
    if let Some(c) = counties.first().filter(|_| counties.len() == 1) {
        let pages = st
            .lic
            .county_summary(&c.region, &c.slug)
            .map_or(0, |s| s.pages);
        for p in 1..=pages {
            for l in st
                .lic
                .county(&c.region, &c.slug, p)
                .await
                .map(|x| x.licenses)
                .unwrap_or_default()
            {
                let ok = q
                    .as_deref()
                    .is_none_or(|q| l.callsign == q || l.licensee.contains(q))
                    && mhz
                        .as_deref()
                        .is_none_or(|m| l.frequencies.iter().any(|x| x.mhz == m));
                if ok {
                    rows.push(row(&crate::licenses::key(&c.region, &c.slug), &l))
                }
            }
        }
    } else if let Some((l, keys)) = match &q {
        Some(q) => st.lic.callsign(q).await,
        None => None,
    } {
        if keys
            .iter()
            .any(|k| k.split('/').next().is_some_and(|r| f.region_ok(r)))
        {
            rows.push(json!({"counties": keys, "as_of": as_of, "license": l}))
        }
    } else if let Some(m) = &mhz {
        for h in st.lic.mhz(m).await {
            let region = h.county.split('/').next().unwrap_or("");
            if f.region_ok(region) {
                rows.push(json!({"region": region, "county": h.county.split('/').nth(1), "as_of": as_of, "assignment": h}))
            }
        }
    }
    page(&st, rows, &f, &["fcc-uls"])
}

/// Standard envelope: paginated data plus attribution/licensing for every source represented.
fn page(st: &Store, items: Vec<Value>, f: &Filter, sources: &[&str]) -> Json<Value> {
    let (limit, offset) = (
        f.limit.unwrap_or(100).clamp(1, MAX_LIMIT),
        f.offset.unwrap_or(0),
    );
    let total = items.len();
    let data: Vec<Value> = items.into_iter().skip(offset).take(limit).collect();
    Json(
        json!({ "data": data, "meta": { "total": total, "limit": limit, "offset": offset, "attribution": attribution(st, sources) } }),
    )
}
fn attribution(st: &Store, sources: &[&str]) -> Vec<Value> {
    let mut ids: Vec<&str> = sources.to_vec();
    ids.sort();
    ids.dedup();
    ids.iter()
        .filter_map(|id| st.registry.get(id))
        .map(|s| json!({"source": s.id, "attribution": s.attribution, "license": s.license}))
        .collect()
}

fn not_found(what: &str) -> Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({"error": format!("{what} not found")})),
    )
        .into_response()
}
fn prov_ids(p: &[Provenance]) -> impl Iterator<Item = &str> {
    p.iter().map(|p| p.source_id.as_str())
}

async fn countries(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    page(
        &st,
        st.countries.iter().map(|c| json!(c)).collect(),
        &f,
        &[],
    )
}
async fn regions(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let rows = st
        .countries
        .iter()
        .filter(|c| {
            f.country
                .as_deref()
                .is_none_or(|q| c.code.eq_ignore_ascii_case(q))
        })
        .flat_map(|c| {
            c.regions
                .iter()
                .map(move |r| json!({"country": c.code, "region": r}))
        })
        .collect();
    page(&st, rows, &f, &[])
}
async fn children(
    State(st): State<AppState>,
    Path(code): Path<String>,
    Query(f): Query<Filter>,
) -> Response {
    let rows: Vec<Value> = st
        .counties
        .iter()
        .filter(|c| region_matches(&c.region, &code))
        .map(|c| json!(c))
        .collect();
    if rows.is_empty() {
        return not_found("region");
    }
    page(&st, rows, &f, &["census-tiger"]).into_response()
}

fn system_summary(s: &RadioSystem) -> Value {
    json!({"id": s.id, "slug": s.slug, "name": s.name, "region": s.region, "scope": s.scope, "protocol": s.protocol,
           "verification": s.verification, "site_count": s.sites.len(), "talkgroup_count": s.talkgroups.len(),
           "last_modified": openradio_types::last_modified(&s.provenance), "url": Store::system_path(s)})
}
async fn systems(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let q = f.q.as_deref().map(str::to_lowercase);
    let hits: Vec<_> = st
        .systems
        .iter()
        .filter(|s| f.region_ok(&s.region))
        .filter(|s| {
            f.county.as_ref().is_none_or(|c| {
                st.county(&s.region, c)
                    .is_some_and(|k| st.systems_in_county(k).any(|x| x.id == s.id))
            })
        })
        .filter(|s| {
            q.as_ref()
                .is_none_or(|q| s.name.to_lowercase().contains(q) || s.slug.contains(q))
        })
        .collect();
    let src: Vec<&str> = hits.iter().flat_map(|s| prov_ids(&s.provenance)).collect();
    page(
        &st,
        hits.iter().map(|s| system_summary(s)).collect(),
        &f,
        &src,
    )
}
async fn system(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    let mut v = json!(s);
    v["attribution"] = json!(attribution(
        &st,
        &prov_ids(&s.provenance).collect::<Vec<_>>()
    ));
    v["url"] = json!(format!("{}{}", st.base_url, Store::system_path(s)));
    Json(v).into_response()
}
async fn system_sites(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(f): Query<Filter>,
) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    let src: Vec<&str> = s
        .sites
        .iter()
        .flat_map(|x| prov_ids(&x.provenance))
        .collect();
    page(&st, s.sites.iter().map(|x| json!(x)).collect(), &f, &src).into_response()
}
async fn system_talkgroups(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(f): Query<Filter>,
) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    let tgs: Vec<_> = s
        .talkgroups
        .iter()
        .filter(|t| f.id.is_none_or(|i| t.id.get() == i))
        .collect();
    let src: Vec<&str> = tgs.iter().flat_map(|x| prov_ids(&x.provenance)).collect();
    page(&st, tgs.iter().map(|x| json!(x)).collect(), &f, &src).into_response()
}
async fn sites(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let rows: Vec<_> = st
        .systems
        .iter()
        .filter(|s| f.region_ok(&s.region))
        .flat_map(|s| s.sites.iter().map(move |x| (s, x)))
        .filter(|(s, x)| f.county_ok(&st, &s.region, x.county.as_deref()))
        .collect();
    let src: Vec<&str> = rows
        .iter()
        .flat_map(|(_, x)| prov_ids(&x.provenance))
        .collect();
    page(
        &st,
        rows.iter()
            .map(|(s, x)| json!({"system": s.id, "site": x}))
            .collect(),
        &f,
        &src,
    )
}
async fn talkgroups(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let rows: Vec<_> = st
        .systems
        .iter()
        .filter(|s| f.region_ok(&s.region))
        .flat_map(|s| s.talkgroups.iter().map(move |t| (s, t)))
        .filter(|(_, t)| f.id.is_none_or(|i| t.id.get() == i))
        // A talkgroup without its own county inherits a county-scoped system's area.
        .filter(|(s, t)| match &t.county {
            Some(c) => f.county_ok(&st, &s.region, Some(c)),
            None => {
                s.counties
                    .iter()
                    .any(|c| f.county_ok(&st, &s.region, Some(c)))
                    || f.county.is_none()
            }
        })
        .collect();
    let src: Vec<&str> = rows
        .iter()
        .flat_map(|(_, t)| prov_ids(&t.provenance))
        .collect();
    page(
        &st,
        rows.iter()
            .map(|(s, t)| json!({"system": s.id, "talkgroup": t}))
            .collect(),
        &f,
        &src,
    )
}
async fn frequencies(State(st): State<AppState>, Query(f): Query<Filter>) -> Response {
    let want = match f
        .mhz
        .as_deref()
        .map(str::parse::<openradio_types::Frequency>)
    {
        Some(Err(e)) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({"error": e.to_string()})),
            )
                .into_response();
        }
        Some(Ok(x)) => Some(x),
        None => None,
    };
    let (mut rows, mut src) = (Vec::new(), Vec::new());
    for s in st.systems.iter().filter(|s| f.region_ok(&s.region)) {
        for x in s
            .sites
            .iter()
            .filter(|x| f.county_ok(&st, &s.region, x.county.as_deref()))
        {
            for (fr, role) in x
                .control_channels
                .iter()
                .map(|f| (f, "control"))
                .chain(x.frequencies.iter().map(|f| (f, "site")))
            {
                if want.is_none_or(|w| w == *fr) {
                    rows.push(json!({"frequency_hz": fr.hz(), "mhz": fr.to_string(), "role": role, "system": s.id, "site": x.id, "county": x.county}));
                    src.extend(prov_ids(&x.provenance));
                }
            }
        }
    }
    page(&st, rows, &f, &src).into_response()
}
async fn agencies(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let mut rows: Vec<(&str, &str, Vec<&str>)> = Vec::new();
    for s in st.systems.iter().filter(|s| f.region_ok(&s.region)) {
        for t in &s.talkgroups {
            if let Some(a) = t.agency.as_deref() {
                match rows.iter_mut().find(|r| r.0 == a && r.1 == s.region) {
                    Some(r) => r.2.extend(prov_ids(&t.provenance)),
                    None => rows.push((a, &s.region, prov_ids(&t.provenance).collect())),
                }
            }
        }
    }
    rows.sort();
    let src: Vec<&str> = rows.iter().flat_map(|r| r.2.iter().copied()).collect();
    page(
        &st,
        rows.iter()
            .map(|(a, r, _)| json!({"name": a, "region": r}))
            .collect(),
        &f,
        &src,
    )
}
async fn feeds(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    let rows: Vec<&openradio_types::LiveFeed> = st
        .feeds
        .iter()
        .filter(|x| f.region_ok(&x.region))
        .filter(|x| {
            f.county.is_none()
                || x.counties
                    .iter()
                    .any(|c| f.county_ok(&st, &x.region, Some(c)))
        })
        .collect();
    let src: Vec<&str> = rows
        .iter()
        .flat_map(|x| x.provenance.iter().map(|p| p.source_id.as_str()))
        .collect();
    let mut v = page(&st, rows.iter().map(|x| json!(x)).collect(), &f, &src);
    v.0["meta"]["notice"] = json!(
        "Feeds appear only after provider authorization and eligibility review. Streams are served by their providers; Open-Radio Network does not relay third-party audio."
    );
    v
}
async fn sources(State(st): State<AppState>, Query(f): Query<Filter>) -> Json<Value> {
    page(
        &st,
        st.registry
            .sources
            .values()
            .map(|s| source_json(&st, s))
            .collect(),
        &f,
        &[],
    )
}
async fn source(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    match st.registry.get(&id) {
        Some(s) => Json(source_json(&st, s)).into_response(),
        None => not_found("source"),
    }
}
/// Source transparency: a source's policy is public even when its data is not.
fn source_json(st: &Store, s: &openradio_policy::SourcePolicy) -> Value {
    let check = s.check(&st.today);
    json!({"id": s.id, "name": s.name, "class": s.class, "acquisition": s.acquisition, "homepage": s.homepage, "license": s.license,
           "redistribution": s.redistribution, "attribution": s.attribution, "last_policy_review": s.last_policy_review,
           "admitted": check.is_ok(), "publicly_exposed": s.publicly_exposable(&st.today),
           "violations": check.err().unwrap_or_default().iter().map(|v| v.to_string()).collect::<Vec<_>>()})
}

#[derive(Deserialize)]
pub struct PlaylistQuery {
    /// Comma-separated talkgroup IDs; default all.
    talkgroups: Option<String>,
    /// Comma-separated site IDs; default all sites with control channels.
    sites: Option<String>,
    modulation: Option<String>,
    /// Skip talkgroups marked encrypted (default true).
    skip_encrypted: Option<bool>,
}
async fn sdrtrunk_playlist(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<PlaylistQuery>,
) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    let list = |v: &Option<String>| {
        v.as_deref().map(|x| {
            x.split(',')
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
        })
    };
    let (tgs, sites) = (list(&q.talkgroups), list(&q.sites));
    let modulation = if q
        .modulation
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("cqpsk"))
    {
        Modulation::CQPSK
    } else {
        Modulation::C4FM
    };
    let spec = playlist_spec(
        s,
        modulation,
        |site| sites.as_ref().is_none_or(|w| w.contains(&site.id)),
        |tg| {
            !(q.skip_encrypted.unwrap_or(true) && tg.encrypted)
                && tgs
                    .as_ref()
                    .is_none_or(|w| w.contains(&tg.id.get().to_string()))
        },
    );
    if spec.channels.is_empty() {
        return (StatusCode::UNPROCESSABLE_ENTITY, Json(json!({"error": "no verified control channels are published for this system/site selection yet"}))).into_response();
    }
    match openradio_sdrtrunk::render(&spec) {
        Ok(xml) => playlist_download(s, xml),
        Err(e) => (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"errors": e.iter().map(|x| x.to_string()).collect::<Vec<_>>()})),
        )
            .into_response(),
    }
}

fn playlist_spec(
    s: &RadioSystem,
    modulation: Modulation,
    include_site: impl Fn(&Site) -> bool,
    include_talkgroup: impl Fn(&Talkgroup) -> bool,
) -> PlaylistSpec {
    PlaylistSpec {
        alias_list: s.name.clone(),
        aliases: s
            .talkgroups
            .iter()
            .filter(|t| include_talkgroup(t))
            .map(|t| TalkgroupAlias {
                talkgroup: t.id,
                name: t.alpha_tag.clone(),
                group: t.category.clone(),
                priority: None,
                record: false,
                color: None,
            })
            .collect(),
        channels: s
            .sites
            .iter()
            .filter(|x| !x.control_channels.is_empty() && include_site(x))
            .map(|x| ControlChannel {
                system: s.name.clone(),
                site: x.name.clone(),
                name: format!("{} control", x.name),
                frequencies: x.control_channels.clone(),
                modulation,
                enabled: true,
                traffic_channel_pool_size: None,
            })
            .collect(),
    }
}

fn unprocessable(msg: &str) -> Response {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(json!({"error": msg})),
    )
        .into_response()
}

fn download(content_type: &str, filename: &str, body: String) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type.to_string()),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{filename}\""),
            ),
        ],
        body,
    )
        .into_response()
}

async fn trunk_recorder_talkgroups(State(st): State<AppState>, Path(id): Path<String>) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    if s.talkgroups.is_empty() {
        return unprocessable("no talkgroups are published for this system yet");
    }
    download(
        "text/csv; charset=utf-8",
        &format!("{}-talkgroups.csv", s.slug),
        exports::trunk_recorder_talkgroups(s),
    )
}

async fn trunk_recorder_system(
    State(st): State<AppState>,
    Path(id): Path<String>,
    Query(q): Query<PlaylistQuery>,
) -> Response {
    let Some(s) = st.system(&id) else {
        return not_found("system");
    };
    let sites: Option<Vec<String>> = q
        .sites
        .as_deref()
        .map(|x| x.split(',').map(|v| v.trim().to_string()).collect());
    let control: Vec<openradio_types::Frequency> = s
        .sites
        .iter()
        .filter(|x| sites.as_ref().is_none_or(|w| w.contains(&x.id)))
        .flat_map(|x| x.control_channels.iter().copied())
        .collect();
    if control.is_empty() {
        return unprocessable(
            "no verified control channels are published for this system/site selection yet",
        );
    }
    let fsk4 = !q
        .modulation
        .as_deref()
        .is_some_and(|m| m.eq_ignore_ascii_case("cqpsk") || m.eq_ignore_ascii_case("qpsk"));
    download(
        "application/json",
        &format!("{}-trunk-recorder.json", s.slug),
        serde_json::to_string_pretty(&exports::trunk_recorder_system(s, &control, fsk4))
            .unwrap_or_default(),
    )
}

/// County conventional channels from FCC licences, or the reason there are none.
async fn county_channels(
    st: &Store,
    region: &str,
    county: &str,
) -> Result<(String, String, Vec<exports::ConvChannel>), Response> {
    let region = region.to_uppercase();
    let Some(k) = st.county(&region, county) else {
        return Err(not_found("county"));
    };
    let name = k.display_name();
    let Some(lic) = exports::county_licences(st, k).await else {
        return Err(unprocessable(
            "no FCC licence data is loaded for this county",
        ));
    };
    let ch = exports::conventional_channels(&lic);
    if ch.is_empty() {
        return Err(unprocessable(
            "no analog FM base or repeater frequencies are licensed in this county",
        ));
    }
    Ok((k.slug.clone(), name, ch))
}

async fn county_trunk_recorder(
    State(st): State<AppState>,
    Path((region, county)): Path<(String, String)>,
) -> Response {
    match county_channels(&st, &region, &county).await {
        Ok((slug, name, ch)) => download(
            "text/csv; charset=utf-8",
            &format!("{}-{slug}-channels.csv", region.to_lowercase()),
            exports::trunk_recorder_channels(&name, &ch),
        ),
        Err(r) => r,
    }
}

async fn county_sdrtrunk(
    State(st): State<AppState>,
    Path((region, county)): Path<(String, String)>,
) -> Response {
    match county_channels(&st, &region, &county).await {
        Ok((slug, name, ch)) => {
            match openradio_sdrtrunk::render_conventional(&exports::sdrtrunk_channels(&name, &ch)) {
                Ok(xml) => download(
                    "application/xml; charset=utf-8",
                    &format!("{}-{slug}-sdrtrunk.xml", region.to_lowercase()),
                    xml,
                ),
                Err(e) => (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({"errors": e.iter().map(|x| x.to_string()).collect::<Vec<_>>()})),
                )
                    .into_response(),
            }
        }
        Err(r) => r,
    }
}

fn playlist_download(s: &RadioSystem, xml: String) -> Response {
    (
        [
            (
                header::CONTENT_TYPE,
                "application/xml; charset=utf-8".to_string(),
            ),
            (
                header::CONTENT_DISPOSITION,
                format!("attachment; filename=\"{}-sdrtrunk.xml\"", s.slug),
            ),
        ],
        xml,
    )
        .into_response()
}

pub fn openapi() -> Value {
    let p = |name: &str, desc: &str| json!({"name": name, "in": "query", "required": false, "description": desc, "schema": {"type": "string"}});
    let pg = || vec![p("limit", "1–1000, default 100"), p("offset", "default 0")];
    let path = |name: &str| json!({"name": name, "in": "path", "required": true, "schema": {"type": "string"}});
    let geo = || {
        vec![
            p("region", "ISO 3166-2 code, e.g. US-OH (alias: state=OH)"),
            p("county", "county slug, name or FIPS"),
        ]
    };
    let op = |summary: &str, groups: Vec<Vec<Value>>| json!({"get": {"summary": summary, "parameters": groups.concat(), "responses": {"200": {"description": "OK"}, "404": {"description": "Not found"}}}});
    json!({
        "openapi": "3.1.0",
        "info": {"title": "Open-Radio Network Public API", "version": "1.0.0-alpha",
                 "description": "Free, read-only, no API key required. Every list response carries `meta.attribution` for the sources it contains. Restricted third-party data is never served.",
                 "contact": {"name": PUBLISHER, "url": REPO_URL}},
        "servers": [{"url": "/api/v1"}],
        "paths": {
            "/coverage": op("County inventory and documented coverage, with assessment status", vec![pg(), vec![p("region", "ISO 3166-2 region code"), p("q", "County name or FIPS prefix"), p("status", "all, assessed, in_progress or not_assessed")]]),
            "/countries": op("List countries", vec![pg()]),
            "/regions": op("List first-level regions (states, provinces)", vec![pg(), vec![p("country", "ISO 3166-1 alpha-2")]]),
            "/regions/{code}/children": op("Counties of a region with assessment status", vec![pg(), vec![path("code")]]),
            "/states/{code}/counties": op("Alias of /regions/{code}/children", vec![pg(), vec![path("code")]]),
            "/systems": op("Search radio systems", vec![pg(), geo(), vec![p("q", "name search")]]),
            "/systems/{id}": op("System detail with provenance", vec![vec![path("id")]]),
            "/systems/{id}/sites": op("Sites of a system", vec![pg(), vec![path("id")]]),
            "/systems/{id}/talkgroups": op("Talkgroups of a system", vec![pg(), vec![path("id"), p("id", "talkgroup decimal ID")]]),
            "/systems/{id}/trunk-recorder-talkgroups.csv": op("Trunk Recorder talkgroupsFile CSV for a system", vec![vec![path("id")]]),
            "/systems/{id}/trunk-recorder.json": op("Trunk Recorder config.json systems entry (P25 control channels)", vec![vec![path("id"), p("sites", "comma-separated site IDs"), p("modulation", "c4fm (fsk4, default) | cqpsk (qpsk)")]]),
            "/exports/counties/{region}/{county}/trunk-recorder.csv": op("Trunk Recorder conventional channelFile CSV from a county's FCC analog FM base and repeater licences", vec![vec![path("region"), path("county")]]),
            "/exports/counties/{region}/{county}/sdrtrunk.xml": op("SDRTrunk playlist of conventional analog FM channels from a county's FCC base and repeater licences", vec![vec![path("region"), path("county")]]),
            "/systems/{id}/sdrtrunk.xml": op("Generate an SDRTrunk v4 playlist", vec![vec![path("id"), p("talkgroups", "comma-separated IDs"), p("sites", "comma-separated site IDs"), p("modulation", "c4fm|cqpsk"), p("skip_encrypted", "default true")]]),
            "/sites": op("Sites", vec![pg(), geo()]),
            "/talkgroups": op("Search talkgroups", vec![pg(), geo(), vec![p("id", "decimal ID")]]),
            "/frequencies": op("Search frequencies", vec![pg(), geo(), vec![p("mhz", "e.g. 851.0125")]]),
            "/agencies": op("Agencies", vec![pg(), geo()]),
            "/feeds": op("Authorized live feeds", vec![pg(), geo()]),
            "/licenses": op("FCC ULS public-safety licences by county (active licences, sites in the county only)", vec![pg(), geo(), vec![p("q", "callsign or licensee name"), p("mhz", "e.g. 155.73")]]),
            "/sources": op("Source registry with policy status", vec![pg()]),
            "/sources/{id}": op("One source's policy", vec![vec![path("id")]])
        }
    })
}
