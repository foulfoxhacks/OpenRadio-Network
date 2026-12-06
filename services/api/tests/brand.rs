//! Brand assets present: logo, favicon, Open Graph card. Separate test binary because the asset
//! directory is read once per process.
use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use openradio_api::{Store, audit, router, seo};
use std::path::PathBuf;
use tower::ServiceExt;

const BASE: &str = "https://openradio.example";

async fn get(uri: &str) -> (u16, String, Vec<u8>) {
    let st = Store::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/seed"),
        "2026-12-03",
        BASE,
    )
    .unwrap();
    let res = router(st)
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let ct = res
        .headers()
        .get("content-type")
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let s = res.status().as_u16();
    (
        s,
        ct,
        res.into_body().collect().await.unwrap().to_bytes().to_vec(),
    )
}

#[tokio::test]
async fn brand_files_drive_logo_favicon_and_social_card() {
    let dir = std::env::temp_dir().join(format!("openradio-brand-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("brand")).unwrap();
    // Minimal progressive JPEG header with a 1200 x 630 frame; the route serves the original bytes.
    let jpeg = vec![
        0xff, 0xd8, 0xff, 0xc2, 0x00, 0x11, 0x08, 0x02, 0x76, 0x04, 0xb0, 0x03,
        0x01, 0x11, 0x00, 0x02, 0x11, 0x00, 0x03, 0x11, 0x00, 0xff, 0xd9,
    ];
    // PNG header for the 128px square logo mark.
    let mut png = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".to_vec();
    png.extend(128u32.to_be_bytes());
    png.extend(128u32.to_be_bytes());
    std::fs::write(dir.join("brand/og-card.jpg"), &jpeg).unwrap();
    std::fs::write(dir.join("brand/logo-mark.png"), &png).unwrap();
    // SAFETY: set before any test reads it; this binary has a single test.
    unsafe { std::env::set_var("OPENRADIO_ASSETS", &dir) };

    let (s, _, body) = get("/").await;
    let html = String::from_utf8(body).unwrap();
    assert_eq!(s, 200);
    for want in [
        r#"<meta property="og:image" content="https://openradio.example/assets/brand/og-card.jpg">"#,
        r#"<meta property="og:image:type" content="image/jpeg">"#,
        r#"<meta property="og:image:width" content="1200"><meta property="og:image:height" content="630">"#,
        r#"<meta property="og:image:secure_url" content="https://openradio.example/assets/brand/og-card.jpg">"#,
        r#"<meta name="twitter:card" content="summary_large_image">"#,
        r#"<link rel="icon" type="image/png" href="/assets/brand/logo-mark.png">"#,
        r#"<link rel="apple-touch-icon" href="/assets/brand/logo-mark.png">"#,
        r#"<img class="mark" src="/assets/brand/logo-mark.png" alt="Open-Radio Network logo" width="38" height="38">"#,
        r#""logo":"https://openradio.example/assets/brand/logo-mark.png""#,
        "<title>Open-Radio Network | Public Radio Systems &amp; Frequencies</title>",
    ] {
        assert!(html.contains(want), "missing {want}");
    }
    let (s, ct, bytes) = get("/assets/brand/og-card.jpg").await;
    assert_eq!((s, ct.as_str(), bytes), (200, "image/jpeg", jpeg));
    let (s, ct, bytes) = get("/assets/brand/logo-mark.png").await;
    assert_eq!((s, ct.as_str(), bytes), (200, "image/png", png));
    for bad in [
        "/assets/brand/..%2F..%2FCargo.toml",
        "/assets/other/og-card.jpg",
        "/assets/brand/x.exe",
        "/assets/brand/.hidden.png",
    ] {
        assert_eq!(get(bad).await.0, 404, "{bad}");
    }
    let st = Store::load(
        &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data/seed"),
        "2026-12-03",
        BASE,
    )
    .unwrap();
    let eligible: Vec<String> = seo::eligible_urls(&st)
        .into_iter()
        .map(|e| e.path)
        .collect();
    let report = audit::run(router(st), BASE, &eligible).await;
    assert_eq!(report.blockers(), 0, "{}", report.to_markdown());
    let _ = std::fs::remove_dir_all(&dir);
}
