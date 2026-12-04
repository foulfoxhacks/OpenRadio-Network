//! Cloudflare Worker entry: the same axum router as the native server, over seed data embedded at
//! build time. `OPENRADIO_BASE_URL` sets canonical URLs. With a national licence build, licence
//! detail is read through the `DATA` service binding (the `openradio-data` static-assets Worker).
use http_body_util::BodyExt;
use openradio_api::licenses::{Fetch, Get, Licences};
use std::{cell::RefCell, sync::Arc};
use tower_service::Service;
use worker::{
    Context, Env, Fetcher, HttpRequest, Result, event,
    send::{SendFuture, SendWrapper},
};

static SEED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/seed.rs"));
static SUMMARY: Option<&str> = include!(concat!(env!("OUT_DIR"), "/summary.rs"));

thread_local! {
    /// Router per isolate, rebuilt when the UTC date changes (source-policy review dates depend on it).
    static APP: RefCell<Option<(String, axum::Router)>> = const { RefCell::new(None) };
}

/// Reads derived licence files from the `openradio-data` Worker.
struct Data(SendWrapper<Fetcher>);
impl Fetch for Data {
    fn get(&self, path: &str) -> Get {
        let (f, url) = (self.0.clone(), format!("https://openradio-data/{path}"));
        Box::pin(SendFuture::new(async move {
            let res = f.0.fetch(url, None).await.ok()?;
            if res.status() != 200 {
                return None;
            }
            let bytes = res.into_body().collect().await.ok()?.to_bytes();
            String::from_utf8(bytes.to_vec()).ok()
        }))
    }
}

#[event(fetch)]
async fn fetch(
    req: HttpRequest,
    env: Env,
    _ctx: Context,
) -> Result<axum::http::Response<axum::body::Body>> {
    console_error_panic_hook::set_once();
    let today = openradio_policy::date_from_unix((worker::Date::now().as_millis() / 1000) as i64);
    let mut app = APP.with_borrow_mut(|slot| -> Result<axum::Router> {
        if let Some((_, r)) = slot.as_ref().filter(|(d, _)| *d == today) {
            return Ok(r.clone());
        }
        let base = env
            .var("OPENRADIO_BASE_URL")
            .map(|v| v.to_string())
            .unwrap_or_else(|_| "https://openradio.foulfoxhacks.dev".into());
        let mut store = openradio_api::Store::from_files(SEED, &today, &base)
            .map_err(|e| worker::Error::RustError(e.to_string()))?;
        if let (Some(raw), Ok(data)) = (SUMMARY, env.service("DATA")) {
            let summary =
                serde_json::from_str(raw).map_err(|e| worker::Error::RustError(e.to_string()))?;
            store = store.with_licences(Licences::new(
                summary,
                Arc::new(Data(SendWrapper::new(data))),
            ));
        }
        if let Ok(data) = env.service("DATA") {
            store = store.with_geo(openradio_api::geo::Geo::new(Arc::new(Data(
                SendWrapper::new(data),
            ))));
        }
        let r = openradio_api::router(store);
        *slot = Some((today.clone(), r.clone()));
        Ok(r)
    })?;
    Ok(app.call(req).await?)
}
