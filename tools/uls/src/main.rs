//! `openradio-uls <dir> [--state OH|ALL] [--as-of YYYY-MM-DD] [--seed data/seed] [--out data/seed]`
//!
//! Reads `HD.dat`, `EN.dat`, `LO.dat`, `FR.dat` and `EM.dat` extracted from the FCC ULS licence
//! download `l_LMpriv.zip` (https://data.fcc.gov/download/pub/uls/complete/) and writes
//! `<out>/licenses/<region>/<county-slug>.json` for every county with active non-individual
//! Land Mobile Private license locations. `--state ALL` reads every region in one pass. County names
//! are matched against the Census county lists in `<seed>/regions`; unmatched records are preserved
//! separately in `<out>/unmatched-licenses.json` for later geographic reconciliation.
use std::{collections::HashMap, fs, io::BufReader, path::PathBuf};

struct Dir(PathBuf);
impl openradio_uls::Tables for Dir {
    fn open(&self, t: &str) -> std::io::Result<Box<dyn std::io::BufRead + '_>> {
        Ok(Box::new(BufReader::with_capacity(
            1 << 20,
            fs::File::open(self.0.join(format!("{t}.dat")))?,
        )))
    }
}

/// Upper-case form without accents, punctuation or spaces, used to match ULS county names to Census
/// names ("LA SALLE" = "LaSalle", "BAYAMON" = "Bayamón").
fn norm(s: &str) -> String {
    s.to_uppercase()
        .replace("SAINT ", "ST ")
        .chars()
        .map(|c| match c {
            'Á' | 'À' | 'Â' | 'Ä' => 'A',
            'É' | 'È' | 'Ê' | 'Ë' => 'E',
            'Í' | 'Ì' | 'Î' | 'Ï' => 'I',
            'Ó' | 'Ò' | 'Ô' | 'Ö' => 'O',
            'Ú' | 'Ù' | 'Û' | 'Ü' => 'U',
            'Ñ' => 'N',
            c => c,
        })
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let opt = |k: &str, d: &str| {
        args.iter()
            .position(|a| a == k)
            .and_then(|i| args.get(i + 1))
            .cloned()
            .unwrap_or_else(|| d.into())
    };
    let Some(dir) = args.first().filter(|a| !a.starts_with("--")) else {
        eprintln!(
            "usage: openradio-uls <dir with HD/EN/LO/FR/EM.dat> [--state OH|ALL] [--as-of YYYY-MM-DD] [--seed data/seed] [--out data/seed]"
        );
        std::process::exit(2)
    };
    let (state, as_of) = (opt("--state", "OH").to_uppercase(), opt("--as-of", ""));
    let seed = PathBuf::from(opt("--seed", "data/seed"));
    let out_root = PathBuf::from(opt("--out", &seed.to_string_lossy()));
    // (state, normalised county name) -> (region dir, slug, fips)
    let mut by_name: HashMap<(String, String), (String, String, String)> = HashMap::new();
    for e in fs::read_dir(seed.join("regions"))
        .expect("regions dir")
        .flatten()
    {
        let region = e.file_name().to_string_lossy().to_string();
        let st = region.trim_start_matches("us-").to_uppercase();
        if state != "ALL" && st != state {
            continue;
        }
        let Ok(text) = fs::read_to_string(e.path().join("counties.json")) else {
            continue;
        };
        let doc: serde_json::Value = serde_json::from_str(&text).expect("county json");
        for c in doc["counties"].as_array().unwrap() {
            let name = c["name"].as_str().unwrap();
            let kind = c["kind"].as_str().unwrap_or("county");
            let v = (
                region.clone(),
                c["slug"].as_str().unwrap().to_string(),
                c["fips"].as_str().unwrap().to_string(),
            );
            for k in [norm(name), norm(&format!("{name} {kind}"))] {
                by_name.entry((st.clone(), k)).or_insert_with(|| v.clone());
            }
        }
    }
    let filter = if state == "ALL" { "*" } else { state.as_str() };
    let data = openradio_uls::by_county(&Dir(dir.into()), filter).expect("read ULS tables");
    let (mut files, mut lic, mut freqs, mut unmatched_count) = (0, 0, 0, 0);
    let mut unmatched = Vec::new();
    let mut merged: HashMap<(String, String, String), Vec<openradio_uls::License>> = HashMap::new();
    for (key, licenses) in data {
        let (st, name) = key
            .split_once('|')
            .unwrap_or((state.as_str(), key.as_str()));
        let n = norm(name);
        // DC has one county equivalent, whatever name ULS gives it.
        // Renamed or merged county equivalents (Census Bureau change notes); split ones stay unmatched.
        let n = match (st, n.as_str()) {
            ("DC", _) => norm("District of Columbia"),
            ("SD", "SHANNON") => norm("Oglala Lakota"),
            ("AK", "WADEHAMPTON") => norm("Kusilvak"),
            ("VA", "BEDFORDCITY") => norm("Bedford County"),
            _ => n,
        };
        let hit = by_name
            .get(&(st.to_string(), n.clone()))
            .or_else(|| by_name.get(&(st.to_string(), n.trim_end_matches("COUNTY").to_string())))
            .or_else(|| by_name.get(&(st.to_string(), format!("{n}ISLAND"))));
        let Some(v) = hit else {
            unmatched_count += licenses.len();
            eprintln!(
                "preserved unmatched ULS county {st} {name:?} ({} licences)",
                licenses.len()
            );
            unmatched.push(serde_json::json!({
                "state": st,
                "source_county": name,
                "license_count": licenses.len(),
                "licenses": licenses
            }));
            continue;
        };
        merged.entry(v.clone()).or_default().extend(licenses);
    }
    for ((region, slug, fips), licenses) in merged {
        let out = out_root.join("licenses").join(&region);
        fs::create_dir_all(&out).unwrap();
        lic += licenses.len();
        freqs += licenses.iter().map(|l| l.frequencies.len()).sum::<usize>();
        let doc = serde_json::json!({"source_id": "fcc-uls", "dataset": "l_LMpriv", "as_of": as_of, "county": slug, "fips": fips, "licenses": licenses});
        fs::write(
            out.join(format!("{slug}.json")),
            serde_json::to_string(&doc).unwrap() + "\n",
        )
        .unwrap();
        files += 1;
    }
    fs::create_dir_all(&out_root).unwrap();
    let unmatched_json = serde_json::to_string_pretty(&serde_json::json!({
        "source_id": "fcc-uls",
        "dataset": "l_LMpriv",
        "as_of": as_of,
        "unmatched_license_count": unmatched_count,
        "entries": unmatched
    }))
    .unwrap();
    fs::write(
        out_root.join("unmatched-licenses.json"),
        format!("{unmatched_json}\\n"),
    )
    .unwrap();
    eprintln!(
        "wrote {files} county files: {lic} licence entries, {freqs} frequency rows; preserved {unmatched_count} unmatched licence entries in unmatched-licenses.json"
    );
}
