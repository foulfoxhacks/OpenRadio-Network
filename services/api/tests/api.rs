use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use openradio_api::{Store, audit, router, seo};
use serde_json::Value;
use std::path::PathBuf;
use tower::ServiceExt;

const TODAY: &str = "2026-12-03";
const BASE: &str = "https://openradio.example";
fn data() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/seed")
}
fn store() -> Store {
    Store::load(&data(), TODAY, BASE).unwrap()
}

async fn get_with(st: Store, uri: &str) -> (u16, String, String) {
    let res = router(st)
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let ct = res
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let status = res.status().as_u16();
    (
        status,
        ct,
        String::from_utf8(res.into_body().collect().await.unwrap().to_bytes().to_vec()).unwrap(),
    )
}
async fn get(uri: &str) -> (u16, String, String) {
    get_with(store(), uri).await
}
async fn json(uri: &str) -> Value {
    let (s, _, b) = get(uri).await;
    assert_eq!(s, 200, "{uri}: {b}");
    serde_json::from_str(&b).unwrap()
}

/// Temporary data dir seeded from the real registry and geography, plus the given system files.
fn temp_data(tag: &str, systems: &[(&str, String)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("openradio-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["countries", "regions/us-oh", "sources", "systems"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap()
    }
    for f in [
        "countries/us.json",
        "regions/us-oh/counties.json",
        "sources/registry.json",
    ] {
        std::fs::copy(data().join(f), dir.join(f)).unwrap();
    }
    for (name, body) in systems {
        std::fs::write(dir.join("systems").join(name), body).unwrap()
    }
    dir
}
fn prov(src: &str) -> String {
    format!(r#"[{{"source_id":"{src}","observed_at":"2026-12-01"}}]"#)
}

#[tokio::test]
async fn ohio_has_88_counties_and_every_assessment_is_cited() {
    let v = json("/api/v1/regions/US-OH/children?limit=1000").await;
    assert_eq!(v["meta"]["total"], 88);
    assert!(v["data"].as_array().unwrap().iter().all(|c| {
        let a = &c["assessment"];
        a["status"] == "not_assessed" || a["sources"].as_array().is_some_and(|s| !s.is_empty())
    }));
    assert_eq!(v["meta"]["attribution"][0]["source"], "census-tiger");
    assert_eq!(
        json("/api/v1/states/OH/counties?limit=1").await["meta"]["total"],
        88,
        "state alias"
    );
}

#[test]
fn ohio_marcs_presence_is_cited_for_all_88_counties() {
    let st = store();
    let ohio: Vec<_> = st.counties.iter().filter(|c| c.region == "US-OH").collect();
    assert_eq!(ohio.len(), 88);
    assert!(
        ohio.iter()
            .all(|c| c.assessment.statewide_system_presence == openradio_types::Presence::Present)
    );
    assert!(
        ohio.iter()
            .all(|c| c.assessment.status != openradio_types::AssessmentStatus::NotAssessed)
    );
    assert!(ohio.iter().all(|c| {
        c.assessment
            .sources
            .iter()
            .any(|p| p.source_id == "oh-ema-eop")
    }));
    let marcs = st
        .systems
        .iter()
        .find(|s| s.id == "us-oh-marcs-ip")
        .expect("MARCS-IP");
    assert_eq!(marcs.counties.len(), 88);
    assert!(ohio.iter().all(|c| marcs.counties.contains(&c.slug)));
}
#[tokio::test]
async fn pagination_and_filters() {
    let v = json("/api/v1/regions/us-oh/children?limit=10&offset=80").await;
    assert_eq!(
        (
            v["data"].as_array().unwrap().len(),
            v["meta"]["limit"].as_u64()
        ),
        (8, Some(10))
    );
    // The API searches names and slugs, so a MARCS mention in a description is not a hit.
    for (query, id) in [("marcs", "us-oh-marcs-ip"), ("sca8rrs", "us-oh-sca8rrs")] {
        let hits = json(&format!("/api/v1/systems?state=OH&q={query}")).await;
        assert_eq!(hits["meta"]["total"], 1, "query: {query}");
        assert_eq!(hits["data"][0]["id"], id, "query: {query}");
    }
    let ohio_systems = json("/api/v1/systems?region=US-OH&limit=100").await;
    assert_eq!(ohio_systems["meta"]["total"], 6);
    let ohio_ids: Vec<&str> = ohio_systems["data"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|s| s["id"].as_str())
        .collect();
    for id in [
        "us-oh-marcs-ip",
        "us-oh-sca8rrs",
        "us-oh-gcrcn",
        "us-oh-parma-system",
        "us-oh-lucas-county-800mhz",
        "us-oh-city-of-columbus-p25",
    ] {
        assert!(ohio_ids.contains(&id), "missing Ohio system {id}");
    }
    assert_eq!(
        json("/api/v1/systems?limit=100").await["meta"]["total"],
        118
    );
    assert_eq!(
        json("/api/v1/systems?region=US-XX").await["meta"]["total"],
        0
    );
    assert_eq!(
        json("/api/v1/regions?country=US").await["meta"]["total"],
        56
    );
    assert_eq!(get("/api/v1/frequencies?mhz=abc").await.0, 400);
    assert_eq!(get("/api/v1/nope").await.0, 404);
}

#[tokio::test]
async fn restricted_sources_are_visible_as_policy_but_never_admitted() {
    let v = json("/api/v1/sources/broadcastify").await;
    assert_eq!(
        (v["admitted"].as_bool(), v["publicly_exposed"].as_bool()),
        (Some(false), Some(false))
    );
    let rr = json("/api/v1/sources/radioreference-api").await;
    assert!(
        rr["violations"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x.as_str().unwrap().contains("restricted-source"))
    );
}

#[tokio::test]
async fn records_from_unexposable_sources_are_withheld() {
    let a = format!(
        r#"{{"id":"a","slug":"a","name":"Example County System","region":"US-OH","scope":"county","protocol":"p25","counties":["greene-county"],"description":"Fixture.","provenance":{},
        "talkgroups":[{{"id":1,"alpha_tag":"PublicTG","provenance":{}}},{{"id":2,"alpha_tag":"PrivateTG","provenance":{}}}]}}"#,
        prov("openradio-community"),
        prov("openradio-community"),
        prov("user-import")
    );
    let b = format!(
        r#"{{"id":"b","slug":"b","name":"B","region":"US-OH","scope":"county","protocol":"p25","provenance":{}}}"#,
        prov("broadcastify")
    );
    let dir = temp_data("withheld", &[("a.json", a), ("b.json", b)]);
    let st = Store::load(&dir, TODAY, BASE).unwrap();
    assert_eq!(
        (
            st.systems.len(),
            st.systems[0].talkgroups.len(),
            st.withheld
        ),
        (1, 1, 2)
    );
    let (_, _, body) = get_with(st, "/api/v1/talkgroups?county=Greene").await;
    assert!(
        body.contains("PublicTG") && !body.contains("PrivateTG"),
        "{body}"
    );
    let (_, _, page) = get_with(
        Store::load(&dir, TODAY, BASE).unwrap(),
        "/countries/united-states/ohio/greene-county/",
    )
    .await;
    assert!(
        !page.contains("noindex"),
        "county with county-specific records is indexable"
    );
    // The whole site stays audit-clean with real records present.
    let st = Store::load(&dir, TODAY, BASE).unwrap();
    let eligible: Vec<String> = seo::eligible_urls(&st)
        .into_iter()
        .map(|e| e.path)
        .collect();
    assert!(eligible.contains(&"/countries/united-states/ohio/greene-county/".to_string()));
    let report = audit::run(router(st), BASE, &eligible).await;
    assert_eq!(report.blockers(), 0, "{}", report.to_markdown());
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn invalid_references_fail_load() {
    let x = r#"{"id":"x","slug":"x","name":"X","region":"US-OH","scope":"county","protocol":"p25","counties":["atlantis"],"provenance":[{"source_id":"mystery","observed_at":"2026-12-03"}]}"#;
    let dir = temp_data("bad", &[("x.json", x.into())]);
    let err = Store::load(&dir, TODAY, BASE).err().unwrap().to_string();
    assert!(
        err.contains("unknown source `mystery`") && err.contains("unknown county `atlantis`"),
        "{err}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn home_has_one_primary_search_and_complete_brand_metadata() {
    let (status, _, html) = get("/").await;
    assert_eq!(status, 200);
    assert_eq!(
        html.matches(r#"class="hero-q""#).count(),
        1,
        "homepage has one prominent directory search"
    );
    assert!(
        !html.contains(r#"class="q""#),
        "duplicate header search is omitted on the homepage"
    );
    assert!(html.contains(
        "<title>US Radio Systems, Frequencies &amp; Talkgroups · Open-Radio Network</title>"
    ));
    assert!(html.contains(r#"<meta name="description" content="Explore US public-safety radio systems, FCC licences, frequencies, trunked sites and talkgroups. Browse by state or county with source citations and a free API.">"#));
    assert!(
        html.contains(r#"<meta name="robots" content="index,follow,max-image-preview:large">"#)
    );
    assert!(html.contains(
        r#"<meta property="og:image" content="https://openradio.example/assets/brand/og-card.svg">"#
    ));
    assert!(html.contains(r#"<meta property="og:image:type" content="image/svg+xml">"#));
    assert!(html.contains(r#"<meta name="twitter:card" content="summary_large_image">"#));
    assert!(html.contains("SearchAction") && html.contains("search_term_string"));
    assert!(html.contains(r#"<link rel="icon" href="/assets/brand/logo-mark.svg">"#));
    let (logo_status, logo_type, logo) = get("/assets/brand/logo-mark.svg").await;
    assert_eq!((logo_status, logo_type.as_str()), (200, "image/svg+xml"));
    assert!(logo.contains("OpenRadio Network mark"));
    let (card_status, card_type, card) = get("/assets/brand/og-card.svg").await;
    assert_eq!((card_status, card_type.as_str()), (200, "image/svg+xml"));
    assert!(card.contains("1200") && card.contains("OpenRadio Network"));
}

#[tokio::test]
async fn pages_are_crawlable_and_thin_pages_noindexed() {
    let (s, ct, html) = get("/countries/united-states/ohio/").await;
    assert_eq!(s, 200);
    assert!(ct.starts_with("text/html"));
    assert!(html.contains(
        r#"<link rel="canonical" href="https://openradio.example/countries/united-states/ohio/">"#
    ));
    assert!(
        html.contains("BreadcrumbList")
            && html.contains("Montgomery County")
            && html.contains("Wyandot County")
    );
    assert!(html.contains(r#""name":"FoulFoxHacks""#) && html.contains("og:title"));
    assert!(!html.contains("noindex"));
    let (_, _, county) = get("/countries/united-states/ohio/montgomery-county/").await;
    assert!(
        !county.contains("noindex") && county.contains(r#"id="licences""#),
        "county with FCC licence records is indexable"
    );
    // Thin-page rule: a county with neither published systems nor license records is noindex.
    let mut thin = store();
    let thin_county = thin
        .counties
        .iter()
        .find(|c| c.region != "US-OH" && thin.systems.iter().all(|s| s.region != c.region))
        .expect("a county without a published system");
    let thin_path = thin.county_path(thin_county);
    let thin_key = format!("{}/{}", thin_county.region, thin_county.slug);
    let mut sum = (*thin.lic.summary).clone();
    sum.counties.remove(&thin_key);
    thin = thin.with_licences(openradio_api::licenses::Licences::new(
        sum,
        std::sync::Arc::new(openradio_api::licenses::Mem(Default::default())),
    ));
    let (_, _, county) = get_with(thin, &thin_path).await;
    assert!(
        county.contains(r#"content="noindex,follow""#),
        "unassessed county without records must be noindex"
    );
    let (_, ct, idx) = get("/sitemap.xml").await;
    assert!(
        ct.starts_with("application/xml")
            && idx.contains("<sitemapindex")
            && idx.contains("/sitemaps/systems.xml")
            && idx.contains("xml-stylesheet")
    );
    let (_, _, regions) = get("/sitemaps/regions.xml").await;
    assert!(
        regions.contains("/countries/united-states/ohio/</loc>")
            && regions.contains("montgomery-county")
    );
    assert_eq!(get("/sitemaps/bogus.xml").await.0, 404);
    assert_eq!(get("/countries/united-states/ohio/atlantis/").await.0, 404);
    let (_, _, llms) = get("/llms.txt").await;
    assert!(llms.starts_with("# Open-Radio Network") && llms.contains("/api/docs/"));
}

#[tokio::test]
async fn seed_site_passes_release_blocking_audit() {
    let st = store();
    let eligible: Vec<String> = seo::eligible_urls(&st)
        .into_iter()
        .map(|e| e.path)
        .collect();
    // One licence page per callsign in the licence data; the weekly FCC refresh changes this count.
    let mut callsigns = 0;
    for r in st.lic.regions() {
        callsigns += st.lic.callsigns(r).await.len();
    }
    assert!(callsigns > 0, "licence fixture has callsigns");
    let report = audit::run(router(st), BASE, &eligible).await;
    assert_eq!(report.blockers(), 0, "{}", report.to_markdown());
    assert!(
        report.html_pages >= 90,
        "crawled all county pages: {}",
        report.html_pages
    );
    // Sitemaps list every eligible page plus one licence page per callsign.
    assert_eq!(report.sitemap_urls, eligible.len() + callsigns);
}

#[tokio::test]
async fn audit_detects_violations() {
    // A router serving deliberately broken pages must produce blocking findings.
    use axum::{response::Html, routing::get};
    let bad = axum::Router::new()
        .route("/", get(|| async { Html(r#"<html><head><title>X</title></head><body><h1>a</h1><h1>b</h1><a href="/missing">m</a><img src="x.png"><script type="application/ld+json">{oops</script></body></html>"#) }))
        .route("/robots.txt", get(|| async { "User-agent: *" }))
        .route("/sitemap.xml", get(|| async { "<sitemapindex></sitemapindex>" }));
    let report = audit::run(bad, BASE, &["/".to_string()]).await;
    let rules: Vec<&str> = report.findings.iter().map(|f| f.rule).collect();
    for want in [
        "robots",
        "llms-txt",
        "sitemap-missing",
        "lang",
        "description",
        "canonical",
        "h1",
        "structured-data",
        "img-alt",
        "broken-link",
    ] {
        assert!(rules.contains(&want), "missing {want}: {rules:?}");
    }
}

#[tokio::test]
async fn system_detail_and_playlist_without_channels() {
    let v = json("/api/v1/systems/marcs-ip").await;
    assert_eq!(v["verification"], "official_source");
    assert!(
        v["provenance"][1]["source_ref"]
            .as_str()
            .unwrap()
            .contains("MPP%2014")
    );
    assert_eq!(v["attribution"][0]["source"], "oh-das-marcs");
    let (s, _, body) = get("/api/v1/systems/marcs-ip/sdrtrunk.xml").await;
    assert_eq!(s, 422, "no verified control channels yet: {body}");
    let (_, _, page) = get("/systems/marcs-ip/").await;
    assert!(
        page.contains("Live feeds: none authorized yet") && page.contains(r#""@type":"Dataset""#)
    );
    assert!(
        page.contains("template=talkgroup-observation.yml")
            && page.contains("system=https%3A%2F%2F")
            && page.contains("%2Fsystems%2Fmarcs-ip%2F"),
        "system pages link to the prefilled talkgroup observation form"
    );
}

#[tokio::test]
async fn openapi_lists_core_endpoints() {
    let v = json("/api/v1/openapi.json").await;
    for p in [
        "/systems",
        "/talkgroups",
        "/frequencies",
        "/feeds",
        "/sources/{id}",
        "/regions/{code}/children",
        "/systems/{id}/sdrtrunk.xml",
    ] {
        assert!(v["paths"].get(p).is_some(), "{p}")
    }
    assert!(json("/api/v1/feeds?region=US-OH").await["meta"]["notice"].is_string());
}

#[test]
fn seed_sql_loads_only_admitted_sources_and_is_idempotent_shaped() {
    let store = openradio_api::Store::load(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/seed"),
        "2026-12-03",
        "https://openradio.example",
    )
    .unwrap();
    let (sql, skipped) = openradio_api::sql::seed_sql(&store);
    assert!(sql.starts_with("-- Generated") && sql.trim_end().ends_with("COMMIT;"));
    for bad in ["radioreference-api", "broadcastify"] {
        assert!(
            skipped.contains(&bad.to_string()),
            "{bad} must not be loaded"
        );
        assert!(!sql.contains(&format!("VALUES ('{bad}'")));
    }
    assert_eq!(sql.matches("INSERT INTO counties").count(), 3234);
    // Every insert is an upsert or follows a delete of the same seed rows, so re-running is safe.
    for line in sql
        .lines()
        .filter(|l| l.starts_with("INSERT INTO") && !l.starts_with("INSERT INTO audit_events"))
    {
        assert!(
            line.contains("ON CONFLICT") || line.starts_with("INSERT INTO provenance_records"),
            "{line}"
        );
    }
    assert!(sql.contains("observation->>'origin' = 'seed'"));
    // Quotes in data are escaped.
    assert!(!sql.contains("O'") || sql.contains("O''"));
}

#[tokio::test]
async fn fcc_licences_are_served_with_attribution() {
    let v = json("/api/v1/licenses?region=US-OH&county=Montgomery&limit=1").await;
    assert!(v["meta"]["total"].as_u64().unwrap() > 0);
    assert_eq!(v["meta"]["attribution"][0]["source"], "fcc-uls");
    let lic = &v["data"][0]["license"];
    assert!(lic["callsign"].is_string() && lic["frequencies"].is_array());
    assert_eq!(
        json("/api/v1/licenses?region=US-XX").await["meta"]["total"],
        0
    );
}

#[tokio::test]
async fn assessed_counties_cite_their_sources() {
    let (_, _, html) = get("/countries/united-states/ohio/summit-county/").await;
    assert!(html.contains(r#"id="assessment-sources""#) && html.contains("co.summitoh.net"));
}

#[tokio::test]
async fn licence_pages_merge_counties_and_link_back() {
    // WPKY337 has sites in five county files; the page merges them.
    let (status, _, html) = get("/licenses/wpky337/").await;
    assert_eq!(status, 200);
    assert!(html.contains("<h1>WPKY337") && !html.contains("noindex"));
    assert!(html.contains("Hancock County") && html.contains("Wyandot County"));
    assert_eq!(
        get("/licenses/WPKY337/").await.0,
        404,
        "one canonical, lower-case URL"
    );
    assert_eq!(get("/licenses/zz0000/").await.0, 404);
    let (_, _, sm) = get("/sitemaps/licenses-us-oh.xml").await;
    assert!(sm.contains("/licenses/wpky337/"));
    let (_, _, marcs) = get("/systems/marcs-ip/").await;
    assert!(marcs.contains("Related FCC trunked licences") && marcs.contains("not as confirmed"));
    assert!(marcs.contains(r#"<span class="badge neutral">FCC licence</span>"#));
    let (_, _, rwc) = get("/systems/phoenix-rwc/").await;
    assert!(!rwc.contains(r#"<span class="badge neutral">FCC licence</span>"#));
}

#[tokio::test]
async fn coverage_filters_pagination_and_canonical_policy() {
    let (_, _, base) = get("/coverage/").await;
    assert!(base.contains("Showing 1–25 of 3234 counties"));
    assert!(!base.contains("noindex"));
    let (status, _, filtered) = get("/coverage/?region=us-oh&q=39001&status=in_progress").await;
    assert_eq!(status, 200);
    assert!(filtered.contains("Adams County, Ohio"));
    assert!(filtered.contains("Showing 1–1 of 1 counties"));
    assert!(filtered.contains("noindex,follow"));
    let (_, _, page) = get("/coverage/?offset=9999").await;
    assert!(page.contains("of 3234 counties"));
    let (_, _, no_match) = get("/coverage/?status=assessed&q=39001").await;
    assert!(no_match.contains("No counties match these filters."));
    let (_, _, assessed) = get("/coverage/?status=assessed").await;
    assert!(assessed.contains("Summit County, Ohio") && assessed.contains("Cuyahoga County, Ohio"));
    let results = json("/api/v1/coverage?region=US-OH&q=39001&status=in_progress").await;
    assert_eq!(results["meta"]["total"], 1);
    assert_eq!(results["data"][0]["county"]["fips"], "39001");
    assert_eq!(results["data"][0]["documented_systems"], 1);
    assert_eq!(results["meta"]["attribution"][0]["source"], "census-tiger");
    let (_, _, sitemap) = get("/sitemaps/pages.xml").await;
    assert!(sitemap.contains("/coverage/</loc>"));
    assert!(!sitemap.contains("/coverage/compare/"));
}

#[tokio::test]
async fn comparison_requires_two_distinct_records() {
    let path = "/coverage/compare/?left=US-OH%2Fmontgomery-county";
    let (_, _, one) = get(path).await;
    assert!(!one.contains("Choose two different counties"));
    let (_, _, same) = get(&format!("{path}&right=US-OH%2Fmontgomery-county")).await;
    assert!(same.contains("Choose two different counties"));
    let (_, _, two) = get(&format!("{path}&right=US-OH%2Fgreene-county")).await;
    assert!(two.contains("Comparison results"));
    assert!(two.contains("39113") && two.contains("39057"));
    assert!(
        two.contains("MARCS (Multi-Agency Radio Communication System)") && two.contains("unknown")
    );
    assert!(two.contains("noindex,follow"));
}

#[tokio::test]
async fn search_matches_published_site_frequencies_and_hex_talkgroups() {
    let fixture = format!(
        r#"{{"id":"example","slug":"example","name":"Example System","region":"US-OH","scope":"county","protocol":"p25","provenance":{},
             "sites":[{{"id":"site","name":"Example Test Site","control_channels":[851012500],"frequencies":[851012500],"provenance":{}}}],
             "talkgroups":[{{"id":42,"alpha_tag":"Example TG","provenance":{}}}]}}"#,
        prov("openradio-community"),
        prov("openradio-community"),
        prov("openradio-community")
    );
    let dir = temp_data("frequency-search", &[("system.json", fixture)]);
    for q in ["851.0125", "851.0125%20MHz", "851012500%20Hz"] {
        let (_, _, body) = get_with(
            Store::load(&dir, TODAY, BASE).unwrap(),
            &format!("/search/?q={q}"),
        )
        .await;
        assert!(body.contains("Frequencies (851.012500 MHz)"));
        assert!(body.contains("Control channel"));
        assert_eq!(body.matches("Example Test Site").count(), 1);
    }
    let (_, _, body) = get_with(Store::load(&dir, TODAY, BASE).unwrap(), "/search/?q=0x2A").await;
    assert!(body.contains("Example TG"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn studio_explains_missing_seed_data() {
    let (_, _, catalog) = get("/tools/sdrtrunk/").await;
    assert!(catalog.contains("SDRTrunk Studio"));
    assert!(catalog.contains("Needs a documented control channel"));
    assert!(catalog.contains("/tools/sdrtrunk/marcs-ip/"));
    let (_, _, detail) = get("/tools/sdrtrunk/marcs-ip/").await;
    assert!(detail.contains("noindex,follow"));
    assert!(detail.contains("The directory needs a sourced P25 control channel"));
    assert!(!detail.contains("Preview playlist"));
}

#[tokio::test]
async fn studio_previews_and_downloads_the_selected_public_records() {
    let fixture = format!(
        r#"{{"id":"demo","slug":"demo","name":"Test P25","region":"US-OH","scope":"county","protocol":"p25","provenance":{},
             "sites":[{{"id":"north","name":"North Site","control_channels":[851012500],"provenance":{}}},
                      {{"id":"south","name":"South Site","control_channels":[852012500],"provenance":{}}}],
             "talkgroups":[{{"id":42,"alpha_tag":"Test Dispatch","provenance":{}}},
                           {{"id":43,"alpha_tag":"Test Encrypted","encrypted":true,"provenance":{}}},
                           {{"id":44,"alpha_tag":"Test Private","provenance":{}}}]}}"#,
        prov("openradio-community"),
        prov("openradio-community"),
        prov("openradio-community"),
        prov("openradio-community"),
        prov("openradio-community"),
        prov("user-import")
    );
    let dir = temp_data("studio", &[("system.json", fixture)]);
    let app = router(Store::load(&dir, TODAY, BASE).unwrap());
    let post = |fields: String| {
        app.clone().oneshot(
            Request::post("/tools/sdrtrunk/demo/")
                .header("content-type", "application/x-www-form-urlencoded")
                .body(Body::from(fields))
                .unwrap(),
        )
    };
    let choices = "site%3Anorth=on&modulation=cqpsk&talkgroup_mode=selected&talkgroup%3A42=on&talkgroup%3A43=on&talkgroup%3A44=on";
    let preview = post(format!("{choices}&action=preview")).await.unwrap();
    assert_eq!(preview.status(), 200);
    assert_eq!(preview.headers()["cache-control"], "no-store");
    let preview = String::from_utf8(
        preview
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(preview.contains("1 site channels · 1 aliases · CQPSK"));
    assert!(preview.contains("851.012500 MHz"));
    assert!(!preview.contains("Test Private"));
    let download = post(format!("{choices}&action=download")).await.unwrap();
    assert_eq!(download.status(), 200);
    assert!(
        download.headers()["content-disposition"]
            .to_str()
            .unwrap()
            .contains("demo-sdrtrunk.xml")
    );
    let xml = String::from_utf8(
        download
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    assert!(xml.contains("Test Dispatch") && !xml.contains("Test Encrypted"));
    assert!(xml.contains("North Site") && !xml.contains("South Site"));
    assert!(openradio_sdrtrunk::validate(&xml).ok());
    let no_aliases =
        post("site%3Anorth=on&modulation=c4fm&talkgroup_mode=none&action=download".into())
            .await
            .unwrap();
    assert_eq!(no_aliases.status(), 200);
    let xml = String::from_utf8(
        no_aliases
            .into_body()
            .collect()
            .await
            .unwrap()
            .to_bytes()
            .to_vec(),
    )
    .unwrap();
    let report = openradio_sdrtrunk::validate(&xml);
    assert!(report.ok() && report.channels == 1 && report.aliases.is_empty());
    let invalid =
        post("site%3Aunknown=on&modulation=c4fm&talkgroup_mode=all&action=download".into())
            .await
            .unwrap();
    assert_eq!(invalid.status(), 422);
    let _ = std::fs::remove_dir_all(&dir);
}

#[tokio::test]
async fn playlist_checker_serves_local_wasm_under_scoped_policy() {
    let app = router(store());
    for (uri, allows_wasm) in [
        ("/tools/sdrtrunk/check/", true),
        ("/tools/sdrtrunk/", false),
    ] {
        let response = app
            .clone()
            .oneshot(Request::get(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let policy = response.headers()["content-security-policy"]
            .to_str()
            .unwrap();
        assert_eq!(policy.contains("'wasm-unsafe-eval'"), allows_wasm);
    }
    let response = app
        .oneshot(
            Request::get("/assets/playlist-check.wasm")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(response.headers()["content-type"], "application/wasm");
    let bytes = response.into_body().collect().await.unwrap().to_bytes();
    assert!(bytes.starts_with(b"\0asm"));
}

#[tokio::test]
async fn indexnow_key_file_and_payload() {
    let key = seo::INDEXNOW_KEY;
    let (s, ct, body) = get(&format!("/{key}.txt")).await;
    assert_eq!(
        (s, ct.starts_with("text/plain"), body.as_str()),
        (200, true, key)
    );
    let p = seo::indexnow_payload(&store());
    assert_eq!(p["host"], "openradio.example");
    assert_eq!(p["keyLocation"], format!("{BASE}/{key}.txt"));
    let urls = p["urlList"].as_array().unwrap();
    assert!(urls.len() > 88 && urls.iter().all(|u| u.as_str().unwrap().starts_with(BASE)));
}

/// Seed files as `(relative path, text)`, plus extra files, for `Store::from_files`.
fn seed_with(extra: &[(&str, String)]) -> Vec<(String, String)> {
    fn walk(root: &std::path::Path, dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(root, &p, out)
            } else if p.extension().is_some_and(|x| x == "json") {
                let rel = p
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                out.push((rel, std::fs::read_to_string(&p).unwrap()))
            }
        }
    }
    let mut out = Vec::new();
    walk(&data(), &data(), &mut out);
    out.extend(extra.iter().map(|(a, b)| (a.to_string(), b.clone())));
    out
}
fn feed_json(url: &str, reviewed: &str) -> String {
    serde_json::json!({
        "slug": "test-fire", "name": "Test Fire Dispatch", "region": "US-OH",
        "counties": ["franklin-county"], "systems": ["marcs-ip"], "category": "fire",
        "provider": "Test provider", "stream_url": url, "status": "authorized",
        "authorization_basis": "Test record", "eligibility_reviewed_at": reviewed,
        "provenance": [{"source_id": "openradio-community", "observed_at": "2026-12-01"}]
    })
    .to_string()
}
fn store_from(files: &[(String, String)]) -> Result<Store, openradio_api::store::LoadError> {
    let refs: Vec<(&str, &str)> = files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect();
    Store::from_files(&refs, TODAY, BASE)
}

#[tokio::test]
async fn reviewed_feed_is_listed_and_playable() {
    let files = seed_with(&[(
        "feeds/test-fire.json",
        feed_json("https://stream.example/f.mp3", "2026-12-01"),
    )]);
    let st = || store_from(&files).unwrap();
    let (s, _, page) = get_with(st(), "/listen/").await;
    assert_eq!(s, 200);
    assert!(page.contains("Test Fire Dispatch") && page.contains("1 feed has passed review"));
    let (s, _, page) = get_with(st(), "/listen/test-fire/").await;
    assert_eq!(s, 200);
    assert!(page.contains(r#"<source src="https://stream.example/f.mp3" type="audio/mpeg">"#));
    let (_, _, page) = get_with(st(), "/countries/united-states/ohio/franklin-county/").await;
    assert!(page.contains("Live audio (1)"));
    let (_, _, page) = get_with(st(), "/systems/marcs-ip/").await;
    assert!(page.contains("Live feeds: 1 reviewed."));
    let (_, _, body) = get_with(st(), "/api/v1/feeds?region=US-OH").await;
    let v: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(v["data"][0]["slug"], "test-fire");
}

#[test]
fn unreviewed_or_insecure_feeds_fail_the_build() {
    for (url, date) in [
        ("http://stream.example/f.mp3", "2026-12-01"),
        ("https://stream.example/f.mp3", "2027-01-01"),
    ] {
        let files = seed_with(&[("feeds/bad.json", feed_json(url, date))]);
        assert!(store_from(&files).is_err(), "{url} {date}");
    }
}

#[tokio::test]
async fn no_feeds_means_an_honest_empty_directory() {
    let (s, _, page) = get("/listen/").await;
    assert_eq!(s, 200);
    assert!(page.contains("No feed has passed review yet"));
    let (s, _, page) = get("/favorites/").await;
    assert_eq!(s, 200);
    assert!(page.contains(r#"id="favs""#) && page.contains("noindex"));
}

#[tokio::test]
async fn zip_city_and_state_search() {
    let (_, _, page) = get("/search/?q=43215").await;
    assert!(
        page.contains("ZIP code 43215") && page.contains("Franklin County"),
        "zip"
    );
    let (_, _, page) = get("/search/?q=Columbus%2C%20OH").await;
    assert!(page.contains("Columbus city, OH"), "city");
    assert!(!page.contains("Columbus city, GA"), "state filter");
    let (_, _, page) = get("/search/?q=Ohio").await;
    assert!(page.contains("<h2>State</h2>"), "state");
}

#[tokio::test]
async fn geographic_maps_render() {
    let (_, _, page) = get("/").await;
    assert!(page.contains(r#"class="fp-map geo-map""#));
    let (_, _, page) = get("/countries/united-states/ohio/").await;
    assert!(
        page.contains(r#"class="geo-map county-map""#)
            && page.contains("/countries/united-states/ohio/franklin-county/")
    );
    let (_, _, page) = get("/countries/united-states/ohio/franklin-county/").await;
    assert!(page.contains("c-focus"));
}
