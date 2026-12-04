//! SDRTrunk playlist support.
//!
//! Element and attribute names follow SDRTrunk v1.0.0's Jackson mappings
//! (`PlaylistV2`, `Alias`, `AliasID` subtypes, `Channel`, `SourceConfigTunerMultipleFrequency`,
//! `DecodeConfigP25Phase1`; `PlaylistManager.PLAYLIST_CURRENT_VERSION = 4`). SDRTrunk reads with
//! `FAIL_ON_UNKNOWN_PROPERTIES = false` and unwrapped lists, so we emit only the attributes we set
//! and let SDRTrunk apply its own defaults for the rest.
use openradio_types::{Frequency, TalkgroupId};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

pub const PLAYLIST_VERSION: u32 = 4;
/// SDRTrunk version whose source the format was checked against.
pub const VERIFIED_AGAINST: &str = "SDRTrunk v1.0.0 source (PlaylistV2 / PlaylistManager)";
/// SDRTrunk `Priority`: -1 = do not monitor, 1 (highest) ..= 100 (lowest/default).
pub const DO_NOT_MONITOR: i32 = -1;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TalkgroupAlias {
    pub talkgroup: TalkgroupId,
    pub name: String,
    #[serde(default)]
    pub group: Option<String>,
    #[serde(default)]
    pub priority: Option<i32>,
    #[serde(default)]
    pub record: bool,
    /// Java ARGB int as stored by SDRTrunk.
    #[serde(default)]
    pub color: Option<i32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Modulation {
    #[default]
    C4FM,
    CQPSK,
}

/// A P25 trunked control channel. SDRTrunk follows Phase 2 TDMA traffic channels from a Phase 1
/// FDMA control channel, so the Phase 1 decoder is used for both.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ControlChannel {
    pub system: String,
    pub site: String,
    pub name: String,
    pub frequencies: Vec<Frequency>,
    #[serde(default)]
    pub modulation: Modulation,
    #[serde(default = "yes")]
    pub enabled: bool,
    #[serde(default)]
    pub traffic_channel_pool_size: Option<u32>,
}
fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlaylistSpec {
    pub alias_list: String,
    pub aliases: Vec<TalkgroupAlias>,
    pub channels: Vec<ControlChannel>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Issue {
    #[error("not well-formed XML: {0}")]
    Xml(String),
    #[error("root element must be <playlist>")]
    Root,
    #[error("playlist version {0} is not supported (expected {PLAYLIST_VERSION})")]
    Version(String),
    #[error("alias #{0} has no name")]
    AliasName(usize),
    #[error("alias `{0}` has no list")]
    AliasList(String),
    #[error("talkgroup {tg} is aliased more than once in list `{list}`")]
    DuplicateTalkgroup { list: String, tg: u32 },
    #[error("alias `{0}` has an invalid talkgroup value `{1}`")]
    BadTalkgroup(String, String),
    #[error("alias `{0}` priority {1} is outside -1 or 1..=100")]
    BadPriority(String, i32),
    #[error("channel `{0}` has no frequencies")]
    NoFrequencies(String),
    #[error("channel `{0}` frequency `{1}` is invalid")]
    BadFrequency(String, String),
    #[error("channel `{0}` uses alias list `{1}` which has no aliases")]
    UnknownAliasList(String, String),
    #[error("channel `{0}` is missing <{1}>")]
    MissingConfig(String, &'static str),
}

fn esc(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut o, c| {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&apos;"),
            c if (c as u32) < 0x20 && c != '\t' => {}
            c => o.push(c),
        }
        o
    })
}

/// Render a playlist. Validates the spec first (duplicates, priorities, empty channels).
pub fn render(spec: &PlaylistSpec) -> Result<String, Vec<Issue>> {
    let mut issues = Vec::new();
    let mut seen = BTreeSet::new();
    for a in &spec.aliases {
        if !seen.insert(a.talkgroup) {
            issues.push(Issue::DuplicateTalkgroup {
                list: spec.alias_list.clone(),
                tg: a.talkgroup.get(),
            })
        }
        if let Some(p) = a.priority
            && p != DO_NOT_MONITOR
            && !(1..=100).contains(&p)
        {
            issues.push(Issue::BadPriority(a.name.clone(), p))
        }
    }
    for c in &spec.channels {
        if c.frequencies.is_empty() {
            issues.push(Issue::NoFrequencies(c.name.clone()))
        }
    }
    if !issues.is_empty() {
        return Err(issues);
    }

    let mut x = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"{PLAYLIST_VERSION}\">\n"
    );
    let list = esc(&spec.alias_list);
    for a in &spec.aliases {
        let _ = write!(x, "  <alias name=\"{}\" list=\"{list}\"", esc(&a.name));
        if let Some(g) = &a.group {
            let _ = write!(x, " group=\"{}\"", esc(g));
        }
        if let Some(c) = a.color {
            let _ = write!(x, " color=\"{c}\"");
        }
        let _ = writeln!(
            x,
            ">\n    <id type=\"talkgroup\" value=\"{}\" protocol=\"APCO25\"/>",
            a.talkgroup.get()
        );
        if let Some(p) = a.priority {
            let _ = writeln!(x, "    <id type=\"priority\" priority=\"{p}\"/>");
        }
        if a.record {
            x.push_str("    <id type=\"record\"/>\n");
        }
        x.push_str("  </alias>\n");
    }
    for (i, c) in spec.channels.iter().enumerate() {
        let _ = writeln!(
            x,
            "  <channel system=\"{}\" site=\"{}\" name=\"{}\" enabled=\"{}\" order=\"{}\">",
            esc(&c.system),
            esc(&c.site),
            esc(&c.name),
            c.enabled,
            i + 1
        );
        if !spec.aliases.is_empty() {
            let _ = writeln!(x, "    <alias_list_name>{list}</alias_list_name>");
        }
        let _ = write!(
            x,
            "    <decode_configuration type=\"decodeConfigP25Phase1\" modulation=\"{:?}\"",
            c.modulation
        );
        if let Some(n) = c.traffic_channel_pool_size {
            let _ = write!(x, " traffic_channel_pool_size=\"{n}\"");
        }
        x.push_str("/>\n    <source_configuration type=\"sourceConfigTunerMultipleFrequency\" source_type=\"TUNER_MULTIPLE_FREQUENCIES\" frequency_rotation_delay=\"500\">\n");
        for f in &c.frequencies {
            let _ = writeln!(x, "      <frequency>{}</frequency>", f.hz());
        }
        x.push_str("    </source_configuration>\n  </channel>\n");
    }
    x.push_str("</playlist>\n");
    Ok(x)
}

/// Channel bandwidths SDRTrunk's NBFM decoder accepts (`DecodeConfigAnalog.Bandwidth`,
/// limited to `FM_BANDWIDTHS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum FmBandwidth {
    Bw7_5,
    Bw12_5,
    Bw25_0,
}
impl FmBandwidth {
    fn xml(self) -> &'static str {
        match self {
            Self::Bw7_5 => "BW_7_5",
            Self::Bw12_5 => "BW_12_5",
            Self::Bw25_0 => "BW_25_0",
        }
    }
    /// Narrowest SDRTrunk bandwidth that holds an emission's necessary bandwidth in kHz.
    pub fn for_khz(khz: f64) -> Self {
        if khz <= 7.5 {
            Self::Bw7_5
        } else if khz <= 12.5 {
            Self::Bw12_5
        } else {
            Self::Bw25_0
        }
    }
}

/// A conventional analog FM channel (SDRTrunk `decodeConfigNBFM`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FmChannel {
    pub system: String,
    pub site: String,
    pub name: String,
    pub frequency: Frequency,
    pub bandwidth: FmBandwidth,
    /// Decoder talkgroup that SDRTrunk assigns to calls on this channel: 1..=65535.
    pub talkgroup: u32,
}

/// Render conventional analog FM channels. Channels are written with auto-start off
/// (`enabled="false"`), so nothing starts until the listener picks channels in SDRTrunk.
/// The source is the multiple-frequency tuner source with one frequency, as for P25 channels.
pub fn render_conventional(channels: &[FmChannel]) -> Result<String, Vec<Issue>> {
    let issues: Vec<Issue> = channels
        .iter()
        .filter(|c| !(1..=65_535).contains(&c.talkgroup))
        .map(|c| Issue::BadTalkgroup(c.name.clone(), c.talkgroup.to_string()))
        .collect();
    if !issues.is_empty() {
        return Err(issues);
    }
    let mut x = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<playlist version=\"{PLAYLIST_VERSION}\">\n"
    );
    for (i, c) in channels.iter().enumerate() {
        let _ = writeln!(
            x,
            "  <channel system=\"{}\" site=\"{}\" name=\"{}\" enabled=\"false\" order=\"{}\">",
            esc(&c.system),
            esc(&c.site),
            esc(&c.name),
            i + 1
        );
        let _ = writeln!(
            x,
            "    <decode_configuration type=\"decodeConfigNBFM\" bandwidth=\"{}\" talkgroup=\"{}\"/>",
            c.bandwidth.xml(),
            c.talkgroup
        );
        let _ = writeln!(
            x,
            "    <source_configuration type=\"sourceConfigTunerMultipleFrequency\" source_type=\"TUNER_MULTIPLE_FREQUENCIES\" frequency_rotation_delay=\"500\">\n      <frequency>{}</frequency>\n    </source_configuration>\n  </channel>",
            c.frequency.hz()
        );
    }
    x.push_str("</playlist>\n");
    Ok(x)
}

/// Alias read back from any SDRTrunk playlist.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ParsedAlias {
    pub list: String,
    pub talkgroup: u32,
    pub name: String,
}

#[derive(Debug, Default)]
pub struct Report {
    pub errors: Vec<Issue>,
    pub aliases: Vec<ParsedAlias>,
    pub channels: usize,
}
impl Report {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

fn kids<'a, 'i>(
    n: roxmltree::Node<'a, 'i>,
    tag: &'static str,
) -> impl Iterator<Item = roxmltree::Node<'a, 'i>> {
    n.children().filter(move |c| c.tag_name().name() == tag)
}

/// Validate a playlist produced by us or by SDRTrunk itself, and extract its talkgroup aliases.
pub fn validate(xml: &str) -> Report {
    let mut r = Report::default();
    let doc = match roxmltree::Document::parse(xml) {
        Ok(d) => d,
        Err(e) => {
            r.errors.push(Issue::Xml(e.to_string()));
            return r;
        }
    };
    let root = doc.root_element();
    if root.tag_name().name() != "playlist" {
        r.errors.push(Issue::Root);
        return r;
    }
    match root.attribute("version") {
        Some(v) if v == PLAYLIST_VERSION.to_string() => {}
        v => r.errors.push(Issue::Version(v.unwrap_or("missing").into())),
    }
    let mut lists: BTreeMap<String, BTreeSet<u32>> = BTreeMap::new();
    for (i, a) in kids(root, "alias").enumerate() {
        let Some(name) = a.attribute("name").filter(|s| !s.trim().is_empty()) else {
            r.errors.push(Issue::AliasName(i + 1));
            continue;
        };
        let Some(list) = a.attribute("list") else {
            r.errors.push(Issue::AliasList(name.into()));
            continue;
        };
        let seen = lists.entry(list.into()).or_default();
        for id in kids(a, "id") {
            // SDRTrunk may write the type id as `type` or namespaced `xsi:type`; accept either.
            let ty = id
                .attributes()
                .find(|at| at.name() == "type")
                .map(|at| at.value())
                .unwrap_or("");
            match ty {
                "talkgroup"
                    if id
                        .attribute("protocol")
                        .is_none_or(|p| p.starts_with("APCO25")) =>
                {
                    let raw = id.attribute("value").unwrap_or("");
                    match raw
                        .parse::<u32>()
                        .ok()
                        .and_then(|v| TalkgroupId::new(v).ok())
                    {
                        Some(tg) if !seen.insert(tg.get()) => {
                            r.errors.push(Issue::DuplicateTalkgroup {
                                list: list.into(),
                                tg: tg.get(),
                            })
                        }
                        Some(tg) => r.aliases.push(ParsedAlias {
                            list: list.into(),
                            talkgroup: tg.get(),
                            name: name.into(),
                        }),
                        None => r.errors.push(Issue::BadTalkgroup(name.into(), raw.into())),
                    }
                }
                "priority" => {
                    if let Some(p) = id.attribute("priority").and_then(|p| p.parse::<i32>().ok())
                        && p != DO_NOT_MONITOR
                        && !(1..=100).contains(&p)
                    {
                        r.errors.push(Issue::BadPriority(name.into(), p))
                    }
                }
                _ => {}
            }
        }
    }
    for c in kids(root, "channel") {
        r.channels += 1;
        let name = c.attribute("name").unwrap_or("?").to_string();
        let list = kids(c, "alias_list_name")
            .next()
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim()
            .to_string();
        if !list.is_empty() && !lists.contains_key(&list) {
            r.errors.push(Issue::UnknownAliasList(name.clone(), list))
        }
        if kids(c, "decode_configuration").next().is_none() {
            r.errors
                .push(Issue::MissingConfig(name.clone(), "decode_configuration"))
        }
        let Some(src) = kids(c, "source_configuration").next() else {
            r.errors
                .push(Issue::MissingConfig(name, "source_configuration"));
            continue;
        };
        let freqs: Vec<String> = kids(src, "frequency")
            .filter_map(|f| f.text().map(|t| t.trim().to_string()))
            .chain(src.attribute("frequency").map(String::from))
            .collect();
        if freqs.is_empty()
            && src
                .attribute("source_type")
                .is_some_and(|t| t.starts_with("TUNER"))
        {
            r.errors.push(Issue::NoFrequencies(name.clone()))
        }
        for f in freqs {
            if f.parse::<u64>()
                .ok()
                .and_then(|hz| Frequency::from_hz(hz).ok())
                .is_none()
            {
                r.errors.push(Issue::BadFrequency(name.clone(), f))
            }
        }
    }
    r
}

#[derive(Debug, Default, PartialEq)]
pub struct Diff {
    pub added: Vec<ParsedAlias>,
    pub removed: Vec<ParsedAlias>,
    pub renamed: Vec<(ParsedAlias, String)>,
}

/// Compare the talkgroup aliases of two playlists (keyed by list + talkgroup).
pub fn diff(old: &[ParsedAlias], new: &[ParsedAlias]) -> Diff {
    let key = |a: &ParsedAlias| (a.list.clone(), a.talkgroup);
    let o: BTreeMap<_, _> = old.iter().map(|a| (key(a), a)).collect();
    let n: BTreeMap<_, _> = new.iter().map(|a| (key(a), a)).collect();
    let mut d = Diff::default();
    for (k, a) in &n {
        match o.get(k) {
            None => d.added.push((*a).clone()),
            Some(b) if b.name != a.name => d.renamed.push(((*b).clone(), a.name.clone())),
            _ => {}
        }
    }
    for (k, a) in &o {
        if !n.contains_key(k) {
            d.removed.push((*a).clone())
        }
    }
    d
}

#[derive(Debug, thiserror::Error)]
pub enum CsvError {
    #[error("csv: {0}")]
    Csv(#[from] csv::Error),
    #[error("row {row}: {msg}")]
    Row { row: usize, msg: String },
}

/// Import talkgroups from CSV with headers. Required: `decimal`, `alpha_tag`.
/// Optional: `group` (or `tag`/`category`), `priority`, `record` (true/1/yes).
pub fn talkgroups_from_csv(input: impl std::io::Read) -> Result<Vec<TalkgroupAlias>, CsvError> {
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .flexible(true)
        .from_reader(input);
    let h: Vec<String> = rdr
        .headers()?
        .iter()
        .map(|s| s.to_ascii_lowercase().replace([' ', '-'], "_"))
        .collect();
    let col = |names: &[&str]| names.iter().find_map(|n| h.iter().position(|x| x == n));
    let (dec, tag) = (
        col(&["decimal", "dec", "talkgroup", "tgid"]),
        col(&["alpha_tag", "alias", "name"]),
    );
    let (grp, pri, rec) = (
        col(&["group", "tag", "category"]),
        col(&["priority"]),
        col(&["record"]),
    );
    let (Some(dec), Some(tag)) = (dec, tag) else {
        return Err(CsvError::Row {
            row: 1,
            msg: "need `decimal` and `alpha_tag` columns".into(),
        });
    };
    let mut out = Vec::new();
    for (i, row) in rdr.records().enumerate() {
        let row = row?;
        let n = i + 2;
        let get = |c: Option<usize>| c.and_then(|c| row.get(c)).filter(|s| !s.is_empty());
        let tg = get(Some(dec))
            .and_then(|s| s.parse::<u32>().ok())
            .and_then(|v| TalkgroupId::new(v).ok())
            .ok_or_else(|| CsvError::Row {
                row: n,
                msg: format!("invalid talkgroup `{}`", row.get(dec).unwrap_or("")),
            })?;
        let name = get(Some(tag))
            .ok_or_else(|| CsvError::Row {
                row: n,
                msg: "empty alpha_tag".into(),
            })?
            .to_string();
        let priority = match get(pri) {
            Some(p) => Some(p.parse().map_err(|_| CsvError::Row {
                row: n,
                msg: format!("bad priority `{p}`"),
            })?),
            None => None,
        };
        let record = get(rec)
            .is_some_and(|r| matches!(r.to_ascii_lowercase().as_str(), "true" | "1" | "yes" | "y"));
        out.push(TalkgroupAlias {
            talkgroup: tg,
            name,
            group: get(grp).map(String::from),
            priority,
            record,
            color: None,
        });
    }
    Ok(out)
}

/// Talkgroups that appear more than once.
pub fn duplicates(aliases: &[TalkgroupAlias]) -> Vec<u32> {
    let mut seen = BTreeSet::new();
    let dup: BTreeSet<u32> = aliases
        .iter()
        .map(|a| a.talkgroup.get())
        .filter(|t| !seen.insert(*t))
        .collect();
    dup.into_iter().collect()
}
