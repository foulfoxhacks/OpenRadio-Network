use std::{net::SocketAddr, path::PathBuf};

#[tokio::main]
async fn main() {
    let data =
        PathBuf::from(std::env::var("OPENRADIO_DATA").unwrap_or_else(|_| "data/seed".into()));
    let today = std::env::var("OPENRADIO_TODAY").unwrap_or_else(|_| openradio_policy::today_utc());
    let addr: SocketAddr = std::env::var("OPENRADIO_ADDR")
        .unwrap_or_else(|_| "127.0.0.1:8080".into())
        .parse()
        .expect("OPENRADIO_ADDR");
    let base = std::env::var("OPENRADIO_BASE_URL").unwrap_or_else(|_| format!("http://{addr}"));
    let store = openradio_api::Store::load(&data, &today, &base).unwrap_or_else(|e| {
        eprintln!("data load failed:\n{e}");
        std::process::exit(1)
    });
    eprintln!(
        "loaded {} systems, {} counties ({} records withheld by source policy)",
        store.systems.len(),
        store.counties.len(),
        store.withheld
    );
    let listener = tokio::net::TcpListener::bind(addr).await.expect("bind");
    eprintln!("OpenRadio listening on http://{addr}");
    axum::serve(listener, openradio_api::router(store))
        .with_graceful_shutdown(async {
            let _ = tokio::signal::ctrl_c().await;
        })
        .await
        .unwrap();
}
