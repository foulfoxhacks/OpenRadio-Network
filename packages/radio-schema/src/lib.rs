//! Shared domain types. Every public record carries `Provenance` and a `Verification` state.
use serde::{Deserialize, Serialize};
use std::{fmt, str::FromStr};

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum ValueError {
    #[error("frequency `{0}` is not a valid MHz or Hz value")]
    BadFrequency(String),
    #[error("frequency {0} Hz is outside the supported 25 MHz – 1.3 GHz range")]
    FrequencyOutOfRange(u64),
    #[error("talkgroup {0} is outside the P25 range 1–65535")]
    TalkgroupOutOfRange(u32),
}

/// A radio frequency stored as integer hertz (never floating point).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "serde_json::Value", into = "u64")]
pub struct Frequency(u64);

impl Frequency {
    pub const MIN_HZ: u64 = 25_000_000;
    pub const MAX_HZ: u64 = 1_300_000_000;
    pub fn from_hz(hz: u64) -> Result<Self, ValueError> {
        if (Self::MIN_HZ..=Self::MAX_HZ).contains(&hz) {
            Ok(Self(hz))
        } else {
            Err(ValueError::FrequencyOutOfRange(hz))
        }
    }
    pub fn hz(self) -> u64 {
        self.0
    }
}

/// Accepts "851.0125" / "851.0125 MHz" (MHz, decimal) or "851012500" (Hz, integer).
impl FromStr for Frequency {
    type Err = ValueError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || ValueError::BadFrequency(s.to_string());
        let t = s
            .trim()
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .trim();
        let hz = match t.split_once('.') {
            None => {
                let n: u64 = t.parse().map_err(|_| bad())?;
                if n < 10_000 { n * 1_000_000 } else { n }
            }
            Some((whole, frac)) => {
                if frac.is_empty() || frac.len() > 6 || !frac.chars().all(|c| c.is_ascii_digit()) {
                    return Err(bad());
                }
                let w: u64 = whole.parse().map_err(|_| bad())?;
                let f: u64 = format!("{frac:0<6}").parse().map_err(|_| bad())?;
                w * 1_000_000 + f
            }
        };
        Self::from_hz(hz)
    }
}
impl TryFrom<serde_json::Value> for Frequency {
    type Error = ValueError;
    fn try_from(v: serde_json::Value) -> Result<Self, Self::Error> {
        match v {
            serde_json::Value::Number(n) => Self::from_hz(
                n.as_u64()
                    .ok_or_else(|| ValueError::BadFrequency(n.to_string()))?,
            ),
            serde_json::Value::String(s) => s.parse(),
            other => Err(ValueError::BadFrequency(other.to_string())),
        }
    }
}
impl From<Frequency> for u64 {
    fn from(f: Frequency) -> u64 {
        f.0
    }
}
impl fmt::Display for Frequency {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}.{:06}", self.0 / 1_000_000, self.0 % 1_000_000)
    }
}

/// P25 talkgroup ID (decimal). 0 is "no talkgroup" and is rejected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "u32", into = "u32")]
pub struct TalkgroupId(u32);
impl TalkgroupId {
    pub fn new(v: u32) -> Result<Self, ValueError> {
        if (1..=65_535).contains(&v) {
            Ok(Self(v))
        } else {
            Err(ValueError::TalkgroupOutOfRange(v))
        }
    }
    pub fn get(self) -> u32 {
        self.0
    }
}
impl TryFrom<u32> for TalkgroupId {
    type Error = ValueError;
    fn try_from(v: u32) -> Result<Self, ValueError> {
        Self::new(v)
    }
}
impl From<TalkgroupId> for u32 {
    fn from(t: TalkgroupId) -> u32 {
        t.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Protocol {
    P25Phase1,
    P25Phase2,
    P25,
    Dmr,
    Nxdn,
    AnalogFm,
    Other,
    /// The cited sources do not state the air interface.
    Unknown,
}
impl Protocol {
    pub fn label(self) -> &'static str {
        match self {
            Self::P25Phase1 => "APCO P25 Phase I",
            Self::P25Phase2 => "APCO P25 Phase II",
            Self::P25 => "APCO P25",
            Self::Dmr => "DMR",
            Self::Nxdn => "NXDN",
            Self::AnalogFm => "analog FM",
            Self::Other => "other",
            Self::Unknown => "not yet recorded",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Verification {
    #[default]
    Unverified,
    CommunityConfirmed,
    OfficialSource,
    Disputed,
    Retired,
}
impl Verification {
    pub fn label(self) -> &'static str {
        match self {
            Self::Unverified => "unverified",
            Self::CommunityConfirmed => "community confirmed",
            Self::OfficialSource => "official source",
            Self::Disputed => "disputed",
            Self::Retired => "retired",
        }
    }
}

/// Where a record came from. Conflicting observations are kept side by side, never merged away.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Provenance {
    pub source_id: String,
    #[serde(default)]
    pub source_ref: Option<String>,
    #[serde(default)]
    pub contributor: Option<String>,
    pub observed_at: String,
    #[serde(default)]
    pub verified_at: Option<String>,
    #[serde(default)]
    pub confidence: u8,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Latest YYYY-MM-DD date among observations (ISO dates sort lexically).
pub fn last_modified(p: &[Provenance]) -> Option<&str> {
    p.iter()
        .flat_map(|p| [Some(p.observed_at.as_str()), p.verified_at.as_deref()])
        .flatten()
        .max()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Country {
    pub code: String,
    pub name: String,
    pub slug: String,
    pub regions: Vec<Region>,
}

/// First-level administrative division (US state, Canadian province, ...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Region {
    pub code: String,
    pub name: String,
    pub slug: String,
    /// Local term for the division, e.g. "state", "province".
    pub kind: String,
    #[serde(default)]
    pub fips: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    #[default]
    Unknown,
    Present,
    NotPresent,
    Partial,
}

/// County inventory row. Starts fully "unknown"; nothing is assumed.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CountyAssessment {
    #[serde(default)]
    pub status: AssessmentStatus,
    #[serde(default)]
    pub statewide_system_presence: Presence,
    #[serde(default)]
    pub independent_systems: Presence,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub assessed_at: Option<String>,
    /// Documents the assessment rests on. Required once a county leaves `not_assessed`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<Provenance>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AssessmentStatus {
    #[default]
    NotAssessed,
    InProgress,
    Assessed,
}

/// Second-level division (county, parish, borough, ...).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct County {
    pub fips: String,
    pub name: String,
    /// URL slug including the division term, e.g. `montgomery-county`.
    pub slug: String,
    pub region: String,
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub seat: Option<String>,
    #[serde(default)]
    pub assessment: CountyAssessment,
}
impl County {
    /// Accepts `montgomery-county`, `montgomery`, `Montgomery` or the FIPS code.
    pub fn matches(&self, q: &str) -> bool {
        let q = q.trim().to_ascii_lowercase();
        self.slug == q
            || self.fips == q
            || self.name.to_ascii_lowercase() == q
            || slugify(&self.name) == q
    }
    pub fn display_name(&self) -> String {
        match self.kind.as_deref().unwrap_or("county") {
            "" => self.name.clone(),
            k => format!("{} {}", self.name, title(k)),
        }
    }
}
fn title(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map(|f| f.to_uppercase().chain(c).collect())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RadioSystem {
    pub id: String,
    pub slug: String,
    pub name: String,
    pub region: String,
    pub scope: String,
    pub protocol: Protocol,
    /// County slugs this system is specifically documented in.
    #[serde(default)]
    pub counties: Vec<String>,
    #[serde(default)]
    pub operator: Option<String>,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub verification: Verification,
    pub provenance: Vec<Provenance>,
    #[serde(default)]
    pub sites: Vec<Site>,
    #[serde(default)]
    pub talkgroups: Vec<Talkgroup>,
    /// FCC licensee names (as written in ULS) whose trunked licences are shown as related authorisations.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub license_holders: Vec<String>,
}

/// Publication state of a live audio feed. Drafts and feeds under review are never loaded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedStatus {
    /// Review passed; the provider has not reported the stream online.
    Authorized,
    Live,
    /// Withdrawn for now by the provider; the page stays, the player is hidden.
    Paused,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FeedCategory {
    PublicSafety,
    Law,
    Fire,
    Ems,
    Aviation,
    Rail,
    Marine,
    Weather,
    Amateur,
    Other,
}
impl FeedCategory {
    pub fn label(self) -> &'static str {
        match self {
            Self::PublicSafety => "Public safety (multiple services)",
            Self::Law => "Law enforcement",
            Self::Fire => "Fire",
            Self::Ems => "EMS",
            Self::Aviation => "Aviation",
            Self::Rail => "Rail",
            Self::Marine => "Marine",
            Self::Weather => "Weather",
            Self::Amateur => "Amateur radio",
            Self::Other => "Other",
        }
    }
}

/// An audio stream run by an independent provider on their own receiver. Published only with a
/// recorded authorization basis and eligibility review; OpenRadio links to the provider's stream
/// and never relays third-party audio.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LiveFeed {
    pub slug: String,
    pub name: String,
    pub region: String,
    /// County slugs (within `region`) the feed covers.
    #[serde(default)]
    pub counties: Vec<String>,
    /// Slugs of radio systems monitored.
    #[serde(default)]
    pub systems: Vec<String>,
    pub category: FeedCategory,
    pub provider: String,
    /// HTTPS stream URL played directly by the listener's browser.
    pub stream_url: String,
    /// MIME type of the stream, e.g. `audio/mpeg`.
    #[serde(default = "default_feed_format")]
    pub format: String,
    pub status: FeedStatus,
    /// Why the provider may publish this audio (e.g. own receiver, unencrypted, permitted by law).
    pub authorization_basis: String,
    /// YYYY-MM-DD of the eligibility review.
    pub eligibility_reviewed_at: String,
    #[serde(default)]
    pub description: Option<String>,
    pub provenance: Vec<Provenance>,
}
fn default_feed_format() -> String {
    "audio/mpeg".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Site {
    pub id: String,
    pub name: String,
    /// Source-assigned identifier such as an agency or MARCS site number.
    #[serde(default)]
    pub site_number: Option<String>,
    /// Decimal degrees, only when a cited source supplies coordinates.
    #[serde(default)]
    pub lat: Option<f64>,
    #[serde(default)]
    pub lon: Option<f64>,
    /// Optional geographic/maintenance district identifiers supplied by a source.
    #[serde(default)]
    pub odot_districts: Vec<String>,
    #[serde(default)]
    pub county: Option<String>,
    #[serde(default)]
    pub control_channels: Vec<Frequency>,
    #[serde(default)]
    pub frequencies: Vec<Frequency>,
    #[serde(default)]
    pub verification: Verification,
    pub provenance: Vec<Provenance>,
}

/// FCC-registered antenna structure. This is a separate infrastructure layer, not a
/// radio-system site: proximity does not establish system ownership or operation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntennaStructure {
    pub registration_number: String,
    #[serde(default)]
    pub file_number: Option<String>,
    #[serde(default)]
    pub city: Option<String>,
    pub state: String,
    #[serde(default)]
    pub county_fips: Option<String>,
    #[serde(default)]
    pub county: Option<String>,
    #[serde(default)]
    pub coordinates: Vec<AntennaCoordinate>,
    #[serde(default)]
    pub height_m: Option<f64>,
    #[serde(default)]
    pub ground_elevation_m: Option<f64>,
    #[serde(default)]
    pub overall_height_agl_m: Option<f64>,
    #[serde(default)]
    pub overall_height_amsl_m: Option<f64>,
    #[serde(default)]
    pub structure_type: Option<String>,
    #[serde(default)]
    pub status_code: Option<String>,
    #[serde(default)]
    pub date_constructed: Option<String>,
    #[serde(default)]
    pub date_dismantled: Option<String>,
    #[serde(default)]
    pub faa_study_number: Option<String>,
    #[serde(default)]
    pub verification: Verification,
    pub provenance: Vec<Provenance>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AntennaCoordinate {
    pub lat: f64,
    pub lon: f64,
    #[serde(default)]
    pub coordinate_type: Option<String>,
    #[serde(default)]
    pub array_position: Option<u16>,
    #[serde(default)]
    pub array_total: Option<u16>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Talkgroup {
    pub id: TalkgroupId,
    pub alpha_tag: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub agency: Option<String>,
    #[serde(default)]
    pub county: Option<String>,
    #[serde(default)]
    pub encrypted: bool,
    #[serde(default)]
    pub verification: Verification,
    pub provenance: Vec<Provenance>,
}

pub fn slugify(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c)
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-')
        }
    }
    out.trim_end_matches('-').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn parses_frequencies() {
        assert_eq!("851.0125".parse::<Frequency>().unwrap().hz(), 851_012_500);
        assert_eq!(
            "851.0125 MHz".parse::<Frequency>().unwrap().hz(),
            851_012_500
        );
        assert_eq!("154".parse::<Frequency>().unwrap().hz(), 154_000_000);
        assert_eq!("460025000".parse::<Frequency>().unwrap().hz(), 460_025_000);
        assert_eq!(
            Frequency::from_hz(851_012_500).unwrap().to_string(),
            "851.012500"
        );
        for bad in ["851.01250001", "2400", "abc", "851.", "-1"] {
            assert!(bad.parse::<Frequency>().is_err(), "{bad}")
        }
    }
    #[test]
    fn frequency_json_accepts_hz_or_mhz_string() {
        let f: Vec<Frequency> = serde_json::from_str(r#"[851012500, "851.0125"]"#).unwrap();
        assert_eq!(f[0], f[1]);
        assert!(serde_json::from_str::<Frequency>("5").is_err());
    }
    #[test]
    fn site_model_accepts_coordinates_and_old_records_without_them() {
        let with_coordinates: Site = serde_json::from_str(
            r#"{"id":"site-1","name":"Example","site_number":"01-01","lat":38.7,"lon":-83.3,"county":"adams-county","provenance":[]}"#
        ).unwrap();
        assert_eq!(with_coordinates.site_number.as_deref(), Some("01-01"));
        assert_eq!(with_coordinates.lat, Some(38.7));
        assert_eq!(with_coordinates.lon, Some(-83.3));
        assert!(with_coordinates.odot_districts.is_empty());

        let old_record: Site =
            serde_json::from_str(r#"{"id":"site-2","name":"Legacy","provenance":[]}"#).unwrap();
        assert_eq!(old_record.lat, None);
        assert_eq!(old_record.lon, None);
        assert_eq!(old_record.site_number, None);
        assert!(old_record.odot_districts.is_empty());
    }

    #[test]
    fn antenna_structure_accepts_multiple_coordinate_points() {
        let structure: AntennaStructure = serde_json::from_str(
            r#"{"registration_number":"1234567","state":"OH","coordinates":[{"lat":39.95,"lon":-84.1833333,"coordinate_type":"T","array_position":1,"array_total":1}],"verification":"official_source","provenance":[]}"#
        ).unwrap();
        assert_eq!(structure.registration_number, "1234567");
        assert_eq!(structure.coordinates.len(), 1);
        assert_eq!(structure.coordinates[0].array_position, Some(1));
    }

    #[test]
    fn talkgroup_range() {
        assert!(TalkgroupId::new(0).is_err());
        assert!(TalkgroupId::new(65_536).is_err());
        assert!(serde_json::from_str::<TalkgroupId>("70000").is_err());
        assert_eq!(TalkgroupId::new(1001).unwrap().get(), 1001);
    }
    #[test]
    fn slugs_and_county_matching() {
        assert_eq!(slugify("Van Wert"), "van-wert");
        let c = County {
            fips: "39057".into(),
            name: "Greene".into(),
            slug: "greene-county".into(),
            region: "US-OH".into(),
            kind: None,
            seat: None,
            assessment: Default::default(),
        };
        for q in ["greene-county", "greene", "Greene", "39057"] {
            assert!(c.matches(q), "{q}")
        }
        assert!(!c.matches("green"));
        assert_eq!(c.display_name(), "Greene County");
    }
    #[test]
    fn last_modified_picks_latest() {
        let p = |o: &str, v: Option<&str>| Provenance {
            source_id: "x".into(),
            source_ref: None,
            contributor: None,
            observed_at: o.into(),
            verified_at: v.map(Into::into),
            confidence: 0,
            notes: None,
        };
        assert_eq!(
            last_modified(&[p("2026-01-01", Some("2026-03-01")), p("2026-02-01", None)]),
            Some("2026-03-01")
        );
    }
}
