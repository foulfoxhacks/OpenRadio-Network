//! FCC ULS public access files (pipe-delimited `.dat`, layouts from the FCC "ULS Database
//! Definitions SQL") → per-county license files for the directory. All active Land Mobile Private
//! service codes are retained for entity licensees; individual licensees and contact fields are excluded.
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::BufRead;

/// FCC Land Mobile service codes whose definitions explicitly identify trunked operation.
/// New or unknown service codes remain in the license data but are not asserted to be trunked.
pub const TRUNKED: &[&str] = &[
    "YA", "YB", "YC", "YD", "YE", "YF", "YG", "YI", "YJ", "YK", "YL", "YM", "YO", "YP",
    "YS", "SY", "YU", "YW", "YX", "QT",
];

/// Calls `f` with the fields of every `kind` record of a `.dat` stream. Records start with a
/// two-letter type and `|`; a line that does not is a continuation of a field that held a line break.
/// Bytes are decoded lossily (the files are not guaranteed UTF-8).
pub fn each(
    mut input: impl BufRead,
    kind: &str,
    mut f: impl FnMut(&[&str]),
) -> std::io::Result<()> {
    let (mut cur, mut buf) = (String::new(), Vec::new());
    let mut flush = |cur: &mut String| {
        if cur.starts_with(kind) && cur.as_bytes().get(2) == Some(&b'|') {
            f(&cur.split('|').collect::<Vec<_>>())
        }
        cur.clear()
    };
    loop {
        buf.clear();
        if input.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = String::from_utf8_lossy(&buf);
        let line = line.trim_end_matches(['\r', '\n']);
        let starts = line.len() > 3
            && line.as_bytes()[2] == b'|'
            && line.as_bytes()[..2].iter().all(u8::is_ascii_uppercase);
        if starts {
            flush(&mut cur);
            cur.push_str(line)
        } else if !line.is_empty() {
            cur.push(' ');
            cur.push_str(line)
        }
    }
    flush(&mut cur);
    Ok(())
}

/// Canonical MHz text: `155.730000` → `155.73`.
pub fn mhz(raw: &str) -> String {
    let r = raw.trim();
    if r.contains('.') {
        r.trim_end_matches('0').trim_end_matches('.')
    } else {
        r
    }
    .to_string()
}

fn col<'a>(r: &[&'a str], i: usize) -> &'a str {
    r.get(i).copied().unwrap_or("").trim()
}

/// `MM/DD/YYYY` → `YYYY-MM-DD`.
pub fn iso(d: &str) -> Option<String> {
    let p: Vec<&str> = d.split('/').collect();
    (p.len() == 3 && p[2].len() == 4).then(|| format!("{}-{:0>2}-{:0>2}", p[2], p[0], p[1]))
}

fn coord(r: &[&str], i: usize) -> Option<f64> {
    let (d, m, s, dir) = (
        col(r, i).parse::<f64>().ok()?,
        col(r, i + 1).parse::<f64>().unwrap_or(0.0),
        col(r, i + 2).parse::<f64>().unwrap_or(0.0),
        col(r, i + 3),
    );
    let v = d + m / 60.0 + s / 3600.0;
    Some(((if dir == "S" || dir == "W" { -v } else { v }) * 1e5).round() / 1e5)
}

#[derive(Serialize, Clone)]
pub struct Location {
    pub number: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub city: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lat: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lon: Option<f64>,
}

#[derive(Serialize, Clone)]
pub struct Freq {
    pub mhz: String,
    pub location: u32,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub class: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub emission: Vec<String>,
}

#[derive(Serialize, Clone)]
pub struct License {
    pub callsign: String,
    pub licensee: String,
    pub service: String,
    pub trunked: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub granted: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires: Option<String>,
    pub locations: Vec<Location>,
    pub frequencies: Vec<Freq>,
}

/// Opens one `.dat` table (`"HD"`, `"EN"`, `"LO"`, `"FR"`, `"EM"`) of a ULS licence download.
pub trait Tables {
    fn open(&self, table: &str) -> std::io::Result<Box<dyn BufRead + '_>>;
}

/// Active non-individual Land Mobile Private entity licenses with at least one fixed location in
/// `state` (`*` for every state), keyed `ST|COUNTY`, grouped by the upper-case county name ULS
/// reports for that location. Each county gets only its own locations and their frequencies.
pub fn by_county(f: &impl Tables, state: &str) -> std::io::Result<BTreeMap<String, Vec<License>>> {
    type Key = (String, u32);
    // HD: 1 usi, 4 call_sign, 5 license_status, 6 radio_service_code, 7 grant, 8 expired.
    let mut hd: HashMap<String, [String; 4]> = HashMap::new();
    each(f.open("HD")?, "HD", |r| {
        // The archive itself is the Land Mobile Private service family. Keep every active
        // service code here; the caller separately excludes individual licensees from EN.dat.
        if col(r, 5) == "A" {
            hd.insert(
                col(r, 1).into(),
                [col(r, 4), col(r, 6), col(r, 7), col(r, 8)].map(String::from),
            );
        }
    })?;
    // EN: 5 entity_type (L = licensee), 7 entity_name, 23 applicant_type_code (I = individual).
    let mut en: HashMap<String, String> = HashMap::new();
    let mut individual: BTreeSet<String> = BTreeSet::new();
    each(f.open("EN")?, "EN", |r| {
        if col(r, 5) == "L" && hd.contains_key(col(r, 1)) {
            if col(r, 23) == "I" {
                individual.insert(col(r, 1).into());
            }
            en.insert(col(r, 1).into(), col(r, 7).into());
        }
    })?;
    // LO: 8 location_number, 12 city, 13 county, 14 state, 19-22 lat, 23-26 lon.
    let mut lo: HashMap<Key, (String, Location)> = HashMap::new();
    each(f.open("LO")?, "LO", |r| {
        let usi = col(r, 1);
        if !hd.contains_key(usi)
            || individual.contains(usi)
            || !(state == "*" || col(r, 14).eq_ignore_ascii_case(state))
            || col(r, 13).is_empty()
        {
            return;
        }
        let Ok(n) = col(r, 8).parse::<u32>() else {
            return;
        };
        let city = Some(col(r, 12)).filter(|c| !c.is_empty()).map(String::from);
        lo.insert(
            (usi.into(), n),
            (
                if state == "*" {
                    format!(
                        "{}|{}",
                        col(r, 14).to_uppercase(),
                        col(r, 13).to_uppercase()
                    )
                } else {
                    col(r, 13).to_uppercase()
                },
                Location {
                    number: n,
                    city,
                    lat: coord(r, 19),
                    lon: coord(r, 23),
                },
            ),
        );
    })?;
    // EM: 1 usi, 5 location, 7 frequency, 9 emission_code.
    let mut em: HashMap<(Key, String), BTreeSet<String>> = HashMap::new();
    each(f.open("EM")?, "EM", |r| {
        let k: Key = (col(r, 1).into(), col(r, 5).parse().unwrap_or(0));
        if lo.contains_key(&k) && !col(r, 9).is_empty() {
            em.entry((k, mhz(col(r, 7))))
                .or_default()
                .insert(col(r, 9).into());
        }
    })?;
    // FR: 1 usi, 6 location, 8 class_station_code, 10 frequency_assigned.
    let mut out: BTreeMap<String, BTreeMap<String, License>> = BTreeMap::new();
    each(f.open("FR")?, "FR", |r| {
        let k: Key = (col(r, 1).into(), col(r, 6).parse().unwrap_or(0));
        let Some((county, loc)) = lo.get(&k) else {
            return;
        };
        // Only publish entity licensees with a matching EN licensee row. Do not expose individual
        // license holders or synthesize a name when the entity record is absent.
        if !en.contains_key(&k.0) {
            return;
        }
        let [call, svc, granted, expires] = &hd[&k.0];
        let lic = out
            .entry(county.clone())
            .or_default()
            .entry(k.0.clone())
            .or_insert_with(|| License {
                callsign: call.clone(),
                licensee: en.get(&k.0).cloned().unwrap_or_default(),
                service: svc.clone(),
                trunked: TRUNKED.contains(&svc.as_str()),
                granted: iso(granted),
                expires: iso(expires),
                locations: vec![],
                frequencies: vec![],
            });
        if !lic.locations.iter().any(|l| l.number == loc.number) {
            lic.locations.push(loc.clone());
        }
        let mhz = mhz(col(r, 10));
        let emission = em
            .get(&(k.clone(), mhz.clone()))
            .map(|s| s.iter().cloned().collect())
            .unwrap_or_default();
        let f = Freq {
            mhz,
            location: loc.number,
            class: col(r, 8).into(),
            emission,
        };
        if !lic
            .frequencies
            .iter()
            .any(|x| x.mhz == f.mhz && x.location == f.location && x.class == f.class)
        {
            lic.frequencies.push(f);
        }
    })?;
    Ok(out
        .into_iter()
        .map(|(k, m)| {
            let mut v: Vec<License> = m.into_values().collect();
            for l in &mut v {
                l.locations.sort_by_key(|x| x.number);
                l.frequencies.sort_by(|a, b| {
                    a.mhz
                        .parse::<f64>()
                        .unwrap_or(0.0)
                        .total_cmp(&b.mhz.parse().unwrap_or(0.0))
                        .then(a.location.cmp(&b.location))
                });
            }
            v.sort_by(|a, b| {
                a.licensee
                    .cmp(&b.licensee)
                    .then(a.callsign.cmp(&b.callsign))
            });
            (k, v)
        })
        .collect())
}
