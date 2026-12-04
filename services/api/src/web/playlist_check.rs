//! Playlist checks are served as a standalone page, with files opened only in the browser.
use super::{Page, home_crumb, render};
use crate::AppState;
use axum::{Router, extract::State, http::header, response::Html, routing::get};

pub(crate) const PATH: &str = "/tools/sdrtrunk/check/";

pub(super) fn routes() -> Router<AppState> {
    Router::new()
        .route(PATH, get(page))
        .route(
            "/assets/playlist-check.js",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "text/javascript; charset=utf-8")],
                    include_str!("playlist_check.js"),
                )
            }),
        )
        .route(
            "/assets/playlist-check.wasm",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "application/wasm")],
                    include_bytes!("../../assets/playlist-check.wasm").as_slice(),
                )
            }),
        )
}

async fn page(State(st): State<AppState>) -> Html<String> {
    render(&st, Page {
        title: "SDRTrunk playlist checker".into(),
        desc: "Check SDRTrunk v4 XML and compare P25 talkgroup alias changes in your browser, without uploading the playlist.".into(),
        path: PATH.into(),
        crumbs: vec![home_crumb(), ("SDRTrunk Studio".into(), "/tools/sdrtrunk/".into()), ("Playlist checker".into(), PATH.into())],
        index: true,
        body: r#"<p class="lede">Check SDRTrunk v4 XML for format issues, or compare two versions to see added, removed, and renamed P25 talkgroup aliases.</p>
<div class="studio-overview">
<div><h2>Open playlist files</h2><p>Your XML stays in this browser. Each file can be up to 1 MiB.</p>
<div class="studio-columns playlist-files"><div><label for="playlist-first">Playlist XML</label><input id="playlist-first" type="file" accept=".xml,application/xml,text/xml" autocomplete="off" disabled></div>
<div><label for="playlist-second">Newer version (optional)</label><input id="playlist-second" type="file" accept=".xml,application/xml,text/xml" autocomplete="off" disabled></div></div>
<p><button type="button" class="btn" id="playlist-run" disabled>Check playlists</button></p>
<p id="playlist-status" role="status">Loading the local checker…</p>
<noscript><p>The checker uses JavaScript and WebAssembly to open files on your device.</p></noscript></div></div>
<section id="playlist-results" aria-label="Playlist results"></section>
<h2>What the checker covers</h2><p>It checks the playlist version, channel setup, frequencies, and alias references using the same parser as Studio. Comparison matches aliases by alias list and talkgroup ID. Import compatibility depends on your SDRTrunk version and receiver configuration.</p>
<p><a href="/tools/sdrtrunk/">Back to SDRTrunk Studio</a></p>
<script src="/assets/playlist-check.js" defer></script>"#.into(),
        ld: vec![],
        modified: None,
    })
}
