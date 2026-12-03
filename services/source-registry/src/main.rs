//! `openradio-policy [registry.json] [YYYY-MM-DD]` prints the source policy report and exits 1 if
//! any source's result differs from its `expect` ("pass" by default). Used in CI.
use openradio_policy::{Registry, today_utc};
fn main() {
    let mut a = std::env::args().skip(1);
    let path = a
        .next()
        .unwrap_or_else(|| "data/seed/sources/registry.json".into());
    let today = a
        .next()
        .or_else(|| std::env::var("OPENRADIO_TODAY").ok())
        .unwrap_or_else(today_utc);
    let raw = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let reg = Registry::from_json(&raw).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut failed = false;
    println!("Source policy report for {today}");
    for (id, res, public) in reg.report(&today) {
        let want_pass = reg.get(&id).and_then(|p| p.expect.as_deref()) != Some("reject");
        let status = match &res {
            Ok(()) => "ADMITTED".to_string(),
            Err(v) => format!(
                "REJECTED: {}",
                v.iter()
                    .map(|e| e.to_string())
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
        };
        println!("{id:<24} public={public:<5} {status}");
        if res.is_ok() != want_pass {
            failed = true;
            println!(
                "  ^ unexpected result (expected {})",
                if want_pass { "pass" } else { "reject" }
            );
        }
    }
    std::process::exit(failed as i32);
}
