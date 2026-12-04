//! Server-rendered SDRTrunk Studio over the same published records and renderer as the API.
use super::{Page, badge, enc, esc, home_crumb, missing, render};
use crate::{AppState, Store, playlist_download, playlist_spec};
use axum::{
    Form, Router,
    extract::{DefaultBodyLimit, Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use openradio_sdrtrunk::{Modulation, PlaylistSpec};
use openradio_types::{Protocol, RadioSystem};
use serde_json::json;
use std::{collections::BTreeMap, fmt::Write};

const PATH: &str = "/tools/sdrtrunk/";
const NAME: &str = "SDRTrunk Studio";

pub(super) fn routes() -> Router<AppState> {
    Router::new().route(PATH, get(catalog)).route(
        "/tools/sdrtrunk/{slug}/",
        get(configure)
            .post(submit)
            .layer(DefaultBodyLimit::max(128 * 1024)),
    )
}

pub(super) fn system_path(s: &RadioSystem) -> String {
    format!("{PATH}{}/", enc(&s.slug))
}

fn compatible(s: &RadioSystem) -> bool {
    matches!(
        s.protocol,
        Protocol::P25 | Protocol::P25Phase1 | Protocol::P25Phase2
    )
}

fn ready_sites(s: &RadioSystem) -> usize {
    s.sites
        .iter()
        .filter(|site| !site.control_channels.is_empty())
        .count()
}

fn status(s: &RadioSystem, count: usize) -> &'static str {
    if !compatible(s) {
        "Protocol outside Studio support"
    } else if count == 0 {
        "Needs a documented control channel"
    } else {
        "Ready for playlist export"
    }
}

fn page(st: &Store, system: Option<&RadioSystem>, body: String) -> Html<String> {
    let mut crumbs = vec![home_crumb(), (NAME.into(), PATH.into())];
    let (title, path) = if let Some(s) = system {
        let path = system_path(s);
        crumbs.push((s.name.clone(), path.clone()));
        (format!("{} playlist setup", s.name), path)
    } else {
        (NAME.into(), PATH.into())
    };
    let desc = system.map_or_else(
        || "Choose published P25 sites and talkgroups, preview a playlist, and download SDRTrunk version 4 XML.".into(),
        |s| format!("Check playlist readiness and configure published P25 sites and talkgroups for {}.", s.name),
    );
    let ld = if system.is_none() {
        vec![json!({"@type": "SoftwareApplication", "name": NAME,
            "applicationCategory": "UtilitiesApplication", "operatingSystem": "Web",
            "isAccessibleForFree": true, "offers": {"@type": "Offer", "price": "0", "priceCurrency": "USD"}})]
    } else {
        Vec::new()
    };
    render(
        st,
        Page {
            title,
            desc,
            path,
            crumbs,
            index: system.is_none(),
            body,
            ld,
            modified: None,
        },
    )
}

async fn catalog(State(st): State<AppState>) -> Html<String> {
    let ready = st
        .systems
        .iter()
        .filter(|s| compatible(s) && ready_sites(s) > 0)
        .count();
    let mut body = format!(
        r#"<div class="studio-overview">
<div><p class="lede">Build an SDRTrunk v4 playlist from the OpenRadio P25 directory. Choose sites and talkgroups by name, preview the selection, and download the XML.</p>
<p class="meta">Format checked against {}.</p></div>
<dl class="studio-counts"><div><dt>Systems in directory</dt><dd>{}</dd></div><div><dt>Ready to export</dt><dd>{ready}</dd></div></dl>
</div>
<p class="directory-actions"><a class="btn" href="/tools/sdrtrunk/check/">Check or compare playlist files</a></p>
<h2 id="studio-systems">Choose a system</h2>"#,
        openradio_sdrtrunk::VERIFIED_AGAINST,
        st.systems.len(),
    );
    if ready == 0 {
        body.push_str(r#"<p class="notice">Playlist export needs at least one published P25 site with a documented control channel. Open a system below to check its readiness and source record.</p>"#);
    }
    body.push_str(r#"<div class="scroll" tabindex="0" role="region" aria-label="Studio system catalog"><table><thead><tr><th scope="col">System</th><th scope="col">Protocol</th><th scope="col">Sites with control channels</th><th scope="col">Talkgroups</th><th scope="col">Playlist readiness</th></tr></thead><tbody>"#);
    for s in &st.systems {
        let count = ready_sites(s);
        let _ = write!(
            body,
            r#"<tr><th scope="row"><a href="{}">{}</a></th><td>{}</td><td>{count}</td><td>{}</td><td>{}</td></tr>"#,
            system_path(s),
            esc(&s.name),
            s.protocol.label(),
            s.talkgroups.len(),
            status(s, count)
        );
    }
    body.push_str(r#"</tbody></table></div>
<h2>Import into SDRTrunk</h2><p>In the SDRTrunk playlist editor, add the downloaded XML as a playlist. For scripted exports, use the <a href="/api/docs/">public API reference</a>.</p>"#);
    page(&st, None, body)
}

async fn configure(State(st): State<AppState>, Path(slug): Path<String>) -> Response {
    let Some(s) = st.systems.iter().find(|s| s.slug == slug) else {
        return missing();
    };
    workspace(&st, s, None, None, None).into_response()
}

#[derive(Default)]
struct Selection(BTreeMap<String, String>);

impl Selection {
    fn value(&self, key: &str) -> &str {
        self.0.get(key).map_or("", String::as_str)
    }

    fn contains(&self, key: &str, id: impl std::fmt::Display) -> bool {
        self.value(&format!("{key}:{id}")) == "on"
    }
}

async fn submit(
    State(st): State<AppState>,
    Path(slug): Path<String>,
    Form(fields): Form<BTreeMap<String, String>>,
) -> Response {
    let Some(s) = st.systems.iter().find(|s| s.slug == slug) else {
        return missing();
    };
    let selection = Selection(fields);
    let bad = |message| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            workspace(&st, s, Some(&selection), None, Some(message)),
        )
            .into_response()
    };
    if !compatible(s) || ready_sites(s) == 0 {
        return bad(status(s, ready_sites(s)));
    }
    let modulation = match selection.value("modulation") {
        "c4fm" => Modulation::C4FM,
        "cqpsk" => Modulation::CQPSK,
        _ => return bad("Select a supported modulation."),
    };
    let talkgroup_mode = selection.value("talkgroup_mode");
    let action = selection.value("action");
    if !matches!(talkgroup_mode, "all" | "selected" | "none")
        || !matches!(action, "preview" | "download")
    {
        return bad("Select a valid talkgroup option and try again.");
    }
    let spec = playlist_spec(
        s,
        modulation,
        |site| selection.contains("site", &site.id),
        |tg| {
            (selection.value("include_encrypted") == "on" || !tg.encrypted)
                && match talkgroup_mode {
                    "all" => true,
                    "selected" => selection.contains("talkgroup", tg.id.get()),
                    _ => false,
                }
        },
    );
    if spec.channels.is_empty() {
        return bad("Select at least one site with a documented control channel.");
    }
    if talkgroup_mode == "selected" && spec.aliases.is_empty() {
        return bad(
            "Select at least one eligible talkgroup, or choose a playlist without aliases.",
        );
    }
    let xml = match openradio_sdrtrunk::render(&spec) {
        Ok(xml) if openradio_sdrtrunk::validate(&xml).ok() => xml,
        _ => {
            return bad("The playlist failed format validation. Review the selected records.");
        }
    };
    let mut response = if action == "download" {
        playlist_download(s, xml)
    } else {
        workspace(&st, s, Some(&selection), Some(&spec), None).into_response()
    };
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    response
}

fn workspace(
    st: &Store,
    s: &RadioSystem,
    selection: Option<&Selection>,
    spec: Option<&PlaylistSpec>,
    error: Option<&str>,
) -> Html<String> {
    let count = ready_sites(s);
    let mut body = format!(
        r#"<p class="lede">{}, with {} published sites with control channels and {} talkgroups. See the <a href="{}">system record and sources</a>.</p>"#,
        s.protocol.label(),
        count,
        s.talkgroups.len(),
        esc(&Store::system_path(s)),
    );
    if let Some(error) = error {
        let _ = write!(body, r#"<p class="notice" role="alert">{}</p>"#, esc(error));
    }
    if !compatible(s) || count == 0 {
        let _ = write!(
            body,
            r#"<section class="studio-overview"><div><h2>Playlist readiness</h2><p>{}.</p><p>{}</p></div></section>"#,
            status(s, count),
            if compatible(s) {
                "The directory needs a sourced P25 control channel before this system can be exported."
            } else {
                "Studio exports P25 trunked playlists from the directory."
            }
        );
    } else {
        if let Some(spec) = spec {
            preview(&mut body, spec);
        }
        form(&mut body, s, selection, spec.is_some());
    }
    let _ = write!(
        body,
        r#"<p><a href="{PATH}#studio-systems">Browse Studio systems</a></p>"#
    );
    page(st, Some(s), body)
}

fn form(body: &mut String, s: &RadioSystem, selection: Option<&Selection>, validated: bool) {
    let checked = |yes| if yes { " checked" } else { "" };
    let selected = |yes| if yes { " selected" } else { "" };
    let mode = selection.map_or("all", |s| s.value("talkgroup_mode"));
    let modulation = selection.map_or("c4fm", |s| s.value("modulation"));
    let show_encrypted = s.talkgroups.iter().any(|tg| tg.encrypted);
    let _ = write!(
        body,
        r#"<form class="studio-form" method="post" action="{}"><div class="studio-columns">
<fieldset><legend>Sites</legend><p>Choose the sites to include.</p><div class="studio-picks">"#,
        system_path(s)
    );
    for site in s
        .sites
        .iter()
        .filter(|site| !site.control_channels.is_empty())
    {
        let _ = write!(
            body,
            r#"<label><input type="checkbox" name="site:{}"{}><span><strong>{}</strong><small>{} · {}</small></span></label>"#,
            esc(&site.id),
            checked(selection.is_none_or(|sel| sel.contains("site", &site.id))),
            esc(&site.name),
            esc(&site.id),
            badge(site.verification)
        );
    }
    body.push_str(r#"</div></fieldset><fieldset><legend>Talkgroups and modulation</legend>"#);
    let _ = write!(
        body,
        r#"<label for="talkgroup-mode">Talkgroup aliases</label><select id="talkgroup-mode" name="talkgroup_mode"><option value="all"{}>All eligible talkgroups</option><option value="selected"{}>Only checked talkgroups</option><option value="none"{}>No aliases</option></select>"#,
        selected(mode == "all"),
        selected(mode == "selected"),
        selected(mode == "none")
    );
    if show_encrypted {
        let _ = write!(
            body,
            r#"<label class="studio-checkbox"><input type="checkbox" name="include_encrypted"{}> Include aliases marked encrypted</label><p class="meta">This adds labels to the playlist. Reception still depends on the transmitted signal.</p>"#,
            checked(selection.is_some_and(|sel| sel.value("include_encrypted") == "on"))
        );
    }
    if !s.talkgroups.is_empty() {
        let _ = write!(
            body,
            r#"<details{}><summary>Choose individual talkgroups</summary><div class="studio-picks">"#,
            if mode == "selected" { " open" } else { "" }
        );
        for tg in &s.talkgroups {
            let id = tg.id.get();
            let _ = write!(
                body,
                r#"<label><input type="checkbox" name="talkgroup:{id}"{}><span><strong>{}</strong><small>{id} · {}{}</small></span></label>"#,
                checked(selection.is_some_and(|sel| sel.contains("talkgroup", id))),
                esc(&tg.alpha_tag),
                badge(tg.verification),
                if tg.encrypted { " · encrypted" } else { "" }
            );
        }
        body.push_str("</div></details>");
    }
    let _ = write!(
        body,
        r#"<label for="studio-modulation">Modulation</label><select id="studio-modulation" name="modulation"><option value="c4fm"{}>C4FM</option><option value="cqpsk"{}>CQPSK (LSM / simulcast)</option></select>
</fieldset></div><div class="studio-actions"><button class="btn" name="action" value="preview">Preview playlist</button>"#,
        selected(modulation == "c4fm"),
        selected(modulation == "cqpsk")
    );
    if validated {
        body.push_str(
            r#"<button class="btn secondary" name="action" value="download">Download XML</button>"#,
        );
    }
    body.push_str("</div></form>");
}

fn preview(body: &mut String, spec: &PlaylistSpec) {
    let modulation = match spec.channels[0].modulation {
        Modulation::C4FM => "C4FM",
        Modulation::CQPSK => "CQPSK",
    };
    let _ = write!(
        body,
        r#"<section class="studio-preview" aria-labelledby="playlist-preview"><h2 id="playlist-preview">Playlist preview</h2><p>{} site channels · {} aliases · {modulation}</p><ul>"#,
        spec.channels.len(),
        spec.aliases.len()
    );
    for channel in &spec.channels {
        let frequencies: Vec<_> = channel
            .frequencies
            .iter()
            .map(ToString::to_string)
            .collect();
        let _ = write!(
            body,
            "<li><strong>{}</strong> · {} MHz</li>",
            esc(&channel.site),
            frequencies.join(", ")
        );
    }
    body.push_str("</ul></section>");
}
