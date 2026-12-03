//! `openradio-sql [data-dir] > load.sql` — render the idempotent PostgreSQL load script for the seed
//! data (default `data/seed`, or OPENRADIO_DATA). Apply it with `psql -v ON_ERROR_STOP=1 -f load.sql`
//! after the migrations. Sources that fail the policy check are listed on stderr and not loaded.
fn main() {
    let data = std::env::args()
        .nth(1)
        .or_else(|| std::env::var("OPENRADIO_DATA").ok())
        .unwrap_or_else(|| "data/seed".into());
    let today = std::env::var("OPENRADIO_TODAY").unwrap_or_else(|_| openradio_policy::today_utc());
    let store = openradio_api::Store::load(
        std::path::Path::new(&data),
        &today,
        "https://openradio.example",
    )
    .unwrap_or_else(|e| {
        eprintln!("data load failed:\n{e}");
        std::process::exit(2)
    });
    let (sql, skipped) = openradio_api::sql::seed_sql(&store);
    print!("{sql}");
    eprintln!(
        "openradio-sql: {} counties, {} systems, {} records withheld by policy; sources not loaded (policy): {}",
        store.counties.len(),
        store.systems.len(),
        store.withheld,
        if skipped.is_empty() {
            "none".into()
        } else {
            skipped.join(", ")
        }
    );
}
