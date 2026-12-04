//! `seo-audit [--json out.json] [--md out.md] [--indexnow out.json]` — release-blocking
//! discoverability audit over the seed data. Exits 1 when any blocking finding exists.
//! `--indexnow` also writes the IndexNow submission body for every indexable URL.
use std::path::PathBuf;

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let opt = |k: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
    };
    let data =
        PathBuf::from(std::env::var("OPENRADIO_DATA").unwrap_or_else(|_| "data/seed".into()));
    let base =
        std::env::var("OPENRADIO_BASE_URL").unwrap_or_else(|_| "https://openradio.example".into());
    let today = std::env::var("OPENRADIO_TODAY").unwrap_or_else(|_| openradio_policy::today_utc());
    let store = openradio_api::Store::load(&data, &today, &base).unwrap_or_else(|e| {
        eprintln!("data load failed:\n{e}");
        std::process::exit(2)
    });
    if let Some(p) = opt("--indexnow") {
        let body = openradio_api::seo::indexnow_payload(&store);
        std::fs::write(p, serde_json::to_string_pretty(&body).unwrap()).unwrap()
    }
    let eligible: Vec<String> = openradio_api::seo::eligible_urls(&store)
        .into_iter()
        .map(|e| e.path)
        .collect();
    let report = openradio_api::audit::run(openradio_api::router(store), &base, &eligible).await;
    let md = report.to_markdown();
    println!("{md}");
    if let Some(p) = opt("--json") {
        std::fs::write(p, serde_json::to_string_pretty(&report).unwrap()).unwrap()
    }
    if let Some(p) = opt("--md") {
        std::fs::write(p, &md).unwrap()
    }
    std::process::exit(i32::from(report.blockers() > 0));
}
