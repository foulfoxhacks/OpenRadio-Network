//! Cloudflare Worker entry: the same axum router as the native server, over seed data embedded at
//! build time. `OPENRADIO_BASE_URL` sets canonical URLs.
use std::cell::RefCell;
use tower_service::Service;
use worker::{Context, Env, HttpRequest, Result, event};

static SEED: &[(&str, &str)] = include!(concat!(env!("OUT_DIR"), "/seed.rs"));

thread_local! {
    /// Router per isolate, rebuilt when the UTC date changes (source-policy review dates depend on it).
    static APP: RefCell<Option<(String, axum::Router)>> = const { RefCell::new(None) };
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
        let store = openradio_api::Store::from_files(SEED, &today, &base)
            .map_err(|e| worker::Error::RustError(e.to_string()))?;
        let r = openradio_api::router(store);
        *slot = Some((today.clone(), r.clone()));
        Ok(r)
    })?;
    Ok(app.call(req).await?)
}
