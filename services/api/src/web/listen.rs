//! Live audio: directory of reviewed provider feeds, one player page per feed, the provider
//! application path, and browser-local favorites. Streams play straight from the provider's
//! server; nothing is relayed or recorded here.
use super::{Page, esc, home_crumb, missing, render};
use crate::{AppState, REPO_URL, Store};
use axum::{
    Router,
    extract::{Path, Query, State},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use openradio_types::{FeedStatus, LiveFeed};
use std::fmt::Write;

pub(crate) const PATH: &str = "/listen/";
pub(crate) const FAVORITES: &str = "/favorites/";
const APPLY: &str = "/issues/new?template=feed-provider.yml";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(PATH, get(directory))
        .route("/listen/{slug}/", get(feed))
        .route(FAVORITES, get(favorites))
}

pub(crate) fn feed_path(f: &LiveFeed) -> String {
    format!("/listen/{}/", f.slug)
}

fn status(f: &LiveFeed) -> &'static str {
    match f.status {
        FeedStatus::Live => r#"<span class="badge live">live</span>"#,
        FeedStatus::Authorized => r#"<span class="badge ok">reviewed</span>"#,
        FeedStatus::Paused => r#"<span class="badge warn">paused by provider</span>"#,
    }
}

fn place(st: &Store, f: &LiveFeed) -> String {
    let region = st
        .region(&f.region)
        .map_or(f.region.clone(), |(_, r)| r.name.clone());
    let counties: Vec<String> = f
        .counties
        .iter()
        .filter_map(|c| st.county(&f.region, c))
        .map(|k| {
            format!(
                r#"<a href="{}">{}</a>"#,
                st.county_path(k),
                esc(&k.display_name())
            )
        })
        .collect();
    if counties.is_empty() {
        esc(&region)
    } else {
        format!("{}, {}", counties.join(", "), esc(&region))
    }
}

/// Feed table, used by the directory and the county, region and system pages.
pub(crate) fn table(st: &Store, feeds: &[&LiveFeed]) -> String {
    let mut out = String::from(
        r#"<table><thead><tr><th scope="col">Feed</th><th scope="col">Location</th><th scope="col">Category</th><th scope="col">Provider</th><th scope="col">Status</th></tr></thead><tbody>"#,
    );
    for f in feeds {
        let _ = write!(
            out,
            r#"<tr><td><a href="{}">{}</a></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>"#,
            feed_path(f),
            esc(&f.name),
            place(st, f),
            f.category.label(),
            esc(&f.provider),
            status(f)
        );
    }
    out + "</tbody></table>"
}

/// "Live audio" section for a county, region or system page.
pub(crate) fn section(st: &Store, feeds: &[&LiveFeed], area: &str) -> String {
    if feeds.is_empty() {
        format!(
            r#"<h2 id="live">Live audio</h2><p>No reviewed feed covers {} yet. <a href="{PATH}#provide">Run a receiver here? Apply to provide a feed.</a></p>"#,
            esc(area)
        )
    } else {
        format!(
            r#"<h2 id="live">Live audio ({})</h2>{}"#,
            feeds.len(),
            table(st, feeds)
        )
    }
}

/// Save-to-favorites button; hidden until site.js runs (favorites live in this browser only).
pub(crate) fn fav_button(path: &str, title: &str) -> String {
    format!(
        r#"<p class="fav-row"><button class="btn ghost" type="button" data-fav="{}" data-fav-title="{}" aria-pressed="false" hidden>Save to favorites</button></p>"#,
        esc(path),
        esc(title)
    )
}

#[derive(serde::Deserialize)]
struct DirQuery {
    state: Option<String>,
}

async fn directory(State(st): State<AppState>, Query(q): Query<DirQuery>) -> Html<String> {
    let want = q.state.as_deref().map(str::to_uppercase);
    let shown: Vec<&LiveFeed> = st
        .feeds
        .iter()
        .filter(|f| {
            want.as_deref()
                .is_none_or(|w| f.region.trim_start_matches("US-") == w)
        })
        .collect();
    let n = st.feeds.len();
    let mut body = format!(
        r#"<p class="lede">Live audio comes from independent providers who run their own receivers. A feed is listed only after its authorization basis and an eligibility review are recorded, and it plays straight from the provider's server. {n} feed{} {} passed review.</p>"#,
        if n == 1 { "" } else { "s" },
        if n == 1 { "has" } else { "have" }
    );
    if n == 0 {
        body.push_str(r#"<p class="notice">No feed has passed review yet, so there is nothing to play today. Coverage grows as providers apply.</p>"#);
    } else {
        let mut states: Vec<&str> = st.feeds.iter().map(|f| f.region.as_str()).collect();
        states.dedup();
        let _ = write!(
            body,
            r#"<form class="query-controls" action="{PATH}"><label class="query-field">State<select name="state"><option value="">All states</option>{}</select></label><button class="btn">Show feeds</button></form>"#,
            states
                .iter()
                .map(|c| {
                    let code = c.trim_start_matches("US-");
                    let name = st
                        .region(c)
                        .map_or(code.to_string(), |(_, r)| r.name.clone());
                    format!(
                        r#"<option value="{code}"{}>{}</option>"#,
                        if want.as_deref() == Some(code) {
                            " selected"
                        } else {
                            ""
                        },
                        esc(&name)
                    )
                })
                .collect::<String>()
        );
        if shown.is_empty() {
            body.push_str("<p>No reviewed feed in this state yet.</p>");
        } else {
            body.push_str(&table(&st, &shown));
        }
    }
    let _ = write!(
        body,
        r#"<div class="cards listen-cards"><section class="card" id="provide"><h2>Become a feed provider</h2><ul class="checks"><li class="yes">You run the receiver yourself and control the stream.</li><li class="yes">The transmissions are unencrypted and you may share them where you live.</li><li class="yes">Your stream is served over HTTPS from a server or host you choose.</li><li class="yes">You can pause or withdraw the feed at any time.</li></ul><p><a class="btn" href="{REPO_URL}{APPLY}" rel="nofollow">Apply to provide a feed</a></p></section>
<section class="card"><h2>How listening works</h2><ul class="todo"><li>Find a feed by state, county or radio system, or from any county page.</li><li>Press play: audio comes from the provider's own server, not through Open-Radio Network.</li><li>Save feeds, counties and systems to <a href="{FAVORITES}">favorites</a>; they stay in this browser, with no account.</li><li>Recordings, call archives, alerts and listener counts need the planned receiver network and are not offered yet.</li></ul></section></div>"#
    );
    render(
        &st,
        Page {
            title: "Live scanner audio".into(),
            desc: "Directory of reviewed live radio audio feeds from independent providers, with free listening and no account.".into(),
            path: PATH.into(),
            crumbs: vec![home_crumb(), ("Live audio".into(), PATH.into())],
            index: true,
            body,
            ld: vec![],
            modified: None,
        },
    )
}

async fn feed(State(st): State<AppState>, Path(slug): Path<String>) -> Response {
    let Some(f) = st.feeds.iter().find(|f| f.slug == slug) else {
        return missing();
    };
    let path = feed_path(f);
    let mut body = fav_button(&path, &f.name);
    if f.status == FeedStatus::Paused {
        body.push_str(r#"<p class="notice">The provider has paused this feed.</p>"#);
    } else {
        let _ = write!(
            body,
            r#"<div class="player card"><audio controls preload="none" data-player="player-status"><source src="{}" type="{}">Your browser cannot play this audio.</audio><p class="meta" id="player-status" aria-live="polite">Press play to connect to the provider's stream.</p></div>"#,
            esc(&f.stream_url),
            esc(&f.format)
        );
    }
    let systems: Vec<String> = f
        .systems
        .iter()
        .filter_map(|s| st.systems.iter().find(|x| x.slug == *s))
        .map(|s| {
            format!(
                r#"<a href="{}">{}</a>"#,
                Store::system_path(s),
                esc(&s.name)
            )
        })
        .collect();
    let _ = write!(
        body,
        r#"<dl class="facts"><div><dt>Location</dt><dd>{}</dd></div><div><dt>Category</dt><dd>{}</dd></div><div><dt>Provider</dt><dd>{}</dd></div><div><dt>Systems</dt><dd>{}</dd></div><div><dt>Status</dt><dd>{}</dd></div><div><dt>Eligibility review</dt><dd>{}</dd></div></dl><p><strong>Authorization basis:</strong> {}</p>"#,
        place(&st, f),
        f.category.label(),
        esc(&f.provider),
        if systems.is_empty() {
            "not recorded".into()
        } else {
            systems.join(", ")
        },
        status(f),
        esc(&f.eligibility_reviewed_at),
        esc(&f.authorization_basis)
    );
    if let Some(d) = &f.description {
        let _ = write!(body, "<p>{}</p>", esc(d));
    }
    let region = st.region(&f.region);
    let mut crumbs = vec![home_crumb(), ("Live audio".into(), PATH.into())];
    if let Some((_, r)) = region {
        crumbs.push((
            r.name.clone(),
            format!("{PATH}?state={}", r.code.trim_start_matches("US-")),
        ));
    }
    crumbs.push((f.name.clone(), path.clone()));
    render(
        &st,
        Page {
            title: format!("{} live audio", f.name),
            desc: format!("Listen to {} live: {}.", f.name, f.category.label()),
            path,
            crumbs,
            index: true,
            body,
            ld: vec![],
            modified: Some(f.eligibility_reviewed_at.clone()),
        },
    )
    .into_response()
}

async fn favorites(State(st): State<AppState>) -> Html<String> {
    let body = r#"<p class="lede">Feeds, counties, states and systems you save appear here. They are kept in this browser only: nothing is sent to Open-Radio Network, and no account is needed.</p><ul class="fav-list" id="favs" hidden></ul><p id="favs-empty">Nothing saved yet. Use “Save to favorites” on a county, state, system or feed page.</p><noscript><p>Favorites need JavaScript, because they are stored in your browser.</p></noscript>"#.to_string();
    render(
        &st,
        Page {
            title: "Favorites".into(),
            desc: "Your saved feeds, counties, states and systems, kept in this browser.".into(),
            path: FAVORITES.into(),
            crumbs: vec![home_crumb(), ("Favorites".into(), FAVORITES.into())],
            index: false,
            body,
            ld: vec![],
            modified: None,
        },
    )
}
