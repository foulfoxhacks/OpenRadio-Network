//! Scanner-software exports beyond the SDRTrunk P25 playlist:
//! - Trunk Recorder (formats from its docs/CONFIGURE.md): talkgroupsFile CSV and a `systems` entry
//!   for P25 systems, and a conventional channelFile CSV for a county.
//! - SDRTrunk conventional analog FM channels for a county.
//!
//! County channel lists come from FCC licences: base and repeater stations (classes starting `FB`)
//! with an analog FM emission (`…F3E`), one channel per distinct frequency, trunked licences
//! excluded. A licence shows a frequency is authorised, not that it is in use, and the FCC record
//! carries no CTCSS tone, so no tone is written.
use crate::store::{License, Store};
use openradio_sdrtrunk::{FmBandwidth, FmChannel};
use openradio_types::{County, Frequency, RadioSystem};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::fmt::Write;

/// One conventional channel derived from FCC licences.
#[derive(Debug, Clone, PartialEq)]
pub struct ConvChannel {
    pub frequency: Frequency,
    /// Widest necessary bandwidth (kHz) among the licence's analog FM emissions.
    pub khz: f64,
    pub licensee: String,
    pub callsign: String,
    pub city: String,
}

/// Necessary bandwidth in kHz from an ITU emission designator, e.g. `11K2F3E` → 11.2.
pub fn emission_khz(e: &str) -> Option<f64> {
    let b = e.get(..4)?;
    let (i, unit) = b
        .char_indices()
        .find(|(_, c)| matches!(c, 'H' | 'K' | 'M'))?;
    let n: f64 = format!("{}.{}", &b[..i], &b[i + 1..])
        .trim_end_matches('.')
        .parse()
        .ok()?;
    Some(match unit {
        'H' => n / 1000.0,
        'K' => n,
        _ => n * 1000.0,
    })
}

/// Distinct analog FM base/repeater frequencies of the given (non-trunked) licences, by frequency.
pub fn conventional_channels<'a>(
    licences: impl IntoIterator<Item = &'a License>,
) -> Vec<ConvChannel> {
    let mut by_hz: BTreeMap<u64, ConvChannel> = BTreeMap::new();
    for l in licences.into_iter().filter(|l| !l.trunked) {
        for f in &l.frequencies {
            if !f.class.starts_with("FB") {
                continue;
            }
            let Some(khz) = f
                .emission
                .iter()
                .filter(|e| e.ends_with("F3E"))
                .filter_map(|e| emission_khz(e))
                .reduce(f64::max)
            else {
                continue;
            };
            let Some(frequency) = f
                .mhz
                .parse::<f64>()
                .ok()
                .and_then(|m| Frequency::from_hz((m * 1e6).round() as u64).ok())
            else {
                continue;
            };
            let city = l
                .locations
                .iter()
                .find(|x| x.number == f.location)
                .and_then(|x| x.city.clone())
                .unwrap_or_default();
            by_hz.entry(frequency.hz()).or_insert(ConvChannel {
                frequency,
                khz,
                licensee: l.licensee.clone(),
                callsign: l.callsign.clone(),
                city,
            });
        }
    }
    by_hz.into_values().collect()
}

/// Every licence page of a county, read through the licence store.
pub async fn county_licences(st: &Store, k: &County) -> Option<Vec<License>> {
    let sum = st.lic.county_summary(&k.region, &k.slug)?;
    let mut out = Vec::new();
    for page in 1..=sum.pages.max(1) {
        out.extend(st.lic.county(&k.region, &k.slug, page).await?.licenses);
    }
    Some(out)
}

/// CSV field: quoted when it holds a comma, quote or line break.
fn csv(s: &str) -> String {
    let s = s.replace(['\r', '\n'], " ");
    if s.contains([',', '"']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}
fn alpha(s: &str) -> String {
    s.chars()
        .take(16)
        .collect::<String>()
        .trim_end()
        .to_string()
}

/// Trunk Recorder conventional `channelFile`: one recorder per line, virtual TG numbers 1..n.
pub fn trunk_recorder_channels(county: &str, chans: &[ConvChannel]) -> String {
    let mut out = String::from("TG Number,Frequency,Alpha Tag,Description,Tag,Category\n");
    for (i, c) in chans.iter().enumerate() {
        let desc = if c.city.is_empty() {
            c.licensee.clone()
        } else {
            format!("{} ({})", c.licensee, c.city)
        };
        let _ = writeln!(
            out,
            "{},{},{},{},{},{}",
            i + 1,
            c.frequency.hz(),
            csv(&alpha(&c.licensee)),
            csv(&desc),
            csv(&c.callsign),
            csv(county)
        );
    }
    out
}

/// SDRTrunk conventional analog FM channels for a county (auto-start off).
pub fn sdrtrunk_channels(county: &str, chans: &[ConvChannel]) -> Vec<FmChannel> {
    chans
        .iter()
        .enumerate()
        .map(|(i, c)| FmChannel {
            system: county.to_string(),
            site: c.city.clone(),
            name: format!(
                "{:.4} {}",
                c.frequency.hz() as f64 / 1e6,
                alpha(&c.licensee)
            ),
            frequency: c.frequency,
            bandwidth: FmBandwidth::for_khz(c.khz),
            talkgroup: i as u32 + 1,
        })
        .collect()
}

/// Trunk Recorder `talkgroupsFile` for a system. Mode is D (digital) for P25 talkgroups, with a
/// trailing E when the talkgroup is recorded as encrypted.
pub fn trunk_recorder_talkgroups(s: &RadioSystem) -> String {
    let mut out = String::from("Decimal,Hex,Mode,Alpha Tag,Description,Tag,Category\n");
    for t in &s.talkgroups {
        let id = t.id.get();
        let _ = writeln!(
            out,
            "{id},{id:x},{},{},{},{},{}",
            if t.encrypted { "DE" } else { "D" },
            csv(&alpha(&t.alpha_tag)),
            csv(t.description.as_deref().unwrap_or(&t.alpha_tag)),
            csv(t.agency.as_deref().unwrap_or("")),
            csv(t.category.as_deref().unwrap_or(""))
        );
    }
    out
}

/// Short system name for Trunk Recorder: 4–6 letters and digits, no spaces.
pub fn short_name(slug: &str) -> String {
    let s: String = slug
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(6)
        .collect();
    if s.len() < 4 { format!("{s:x<4}") } else { s }
}

/// Trunk Recorder `systems` entry for a P25 system's published control channels.
pub fn trunk_recorder_system(s: &RadioSystem, control: &[Frequency], fsk4: bool) -> Value {
    json!({
        "shortName": short_name(&s.slug),
        "type": "p25",
        "control_channels": control.iter().map(|f| f.hz()).collect::<Vec<_>>(),
        "modulation": if fsk4 { "fsk4" } else { "qpsk" },
        "talkgroupsFile": format!("{}-talkgroups.csv", s.slug),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{LicenseFrequency, LicenseLocation};

    fn lic(cs: &str, trunked: bool, f: &[(&str, &str, &[&str])]) -> License {
        License {
            callsign: cs.into(),
            licensee: "EXAMPLE COUNTY, FIRE".into(),
            service: "PW".into(),
            trunked,
            granted: None,
            expires: None,
            locations: vec![LicenseLocation {
                number: 1,
                city: Some("EXAMPLEVILLE".into()),
                lat: None,
                lon: None,
            }],
            frequencies: f
                .iter()
                .map(|(mhz, class, em)| LicenseFrequency {
                    mhz: mhz.to_string(),
                    location: 1,
                    class: class.to_string(),
                    emission: em.iter().map(|s| s.to_string()).collect(),
                })
                .collect(),
        }
    }

    #[test]
    fn emission_bandwidths() {
        assert_eq!(emission_khz("11K2F3E"), Some(11.2));
        assert_eq!(emission_khz("20K0F3E"), Some(20.0));
        assert_eq!(emission_khz("8K10F1E"), Some(8.1));
        assert_eq!(emission_khz("F3E"), None);
    }

    #[test]
    fn fcc_licences_become_conventional_channels() {
        let ls = [
            lic(
                "WQX001",
                false,
                &[
                    ("155.475", "FB2", &["11K2F3E", "8K10F1E"]),
                    ("155.475", "FB", &["11K2F3E"]), // duplicate frequency
                    ("154.010", "MO", &["11K2F3E"]), // mobile: not a base output
                    ("453.100", "FB2", &["8K10F1E"]), // digital only
                    ("460.025", "FB", &["20K0F3E"]),
                ],
            ),
            lic("WQX002", true, &[("851.0125", "FB2", &["11K2F3E"])]), // trunked
        ];
        let ch = conventional_channels(&ls);
        assert_eq!(
            ch.iter().map(|c| c.frequency.hz()).collect::<Vec<_>>(),
            [155_475_000, 460_025_000]
        );
        let tr = trunk_recorder_channels("Example County", &ch);
        assert_eq!(
            tr.lines().next(),
            Some("TG Number,Frequency,Alpha Tag,Description,Tag,Category")
        );
        assert!(tr.contains("1,155475000,\"EXAMPLE COUNTY,\",\"EXAMPLE COUNTY, FIRE (EXAMPLEVILLE)\",WQX001,Example County"));
        let fm = sdrtrunk_channels("Example County", &ch);
        assert_eq!(fm[1].bandwidth, FmBandwidth::Bw25_0);
        assert!(openradio_sdrtrunk::render_conventional(&fm).is_ok());
    }

    #[test]
    fn short_names() {
        assert_eq!(short_name("marcs-ip"), "marcsi");
        assert_eq!(short_name("lw"), "lwxx");
    }
}
