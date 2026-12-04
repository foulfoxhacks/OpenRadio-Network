//! `openradio-uls <dir> [--state OH] [--region us-oh] [--as-of YYYY-MM-DD]`
//!
//! Reads `HD.dat`, `EN.dat`, `LO.dat`, `FR.dat` and `EM.dat` extracted from the FCC ULS licence
//! download `l_LMpriv.zip` (https://data.fcc.gov/download/pub/uls/complete/) and writes
//! `data/seed/licenses/<region>/<county-slug>.json` for every county of the region that has an active
//! public-safety licence location. County names are matched against the region's Census county list;
//! unmatched ULS county names are reported and skipped.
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
            "usage: openradio-uls <dir with HD/EN/LO/FR/EM.dat> [--state OH] [--region us-oh] [--as-of YYYY-MM-DD]"
        );
        std::process::exit(2)
    };
    let (state, region, as_of) = (
        opt("--state", "OH"),
        opt("--region", "us-oh"),
        opt("--as-of", ""),
    );
    let seed = PathBuf::from(opt("--seed", "data/seed"));
    let counties: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(seed.join("regions").join(&region).join("counties.json"))
            .expect("county list"),
    )
    .expect("county json");
    let by_name: HashMap<String, (String, String)> = counties["counties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            (
                c["name"].as_str().unwrap().to_uppercase(),
                (
                    c["slug"].as_str().unwrap().into(),
                    c["fips"].as_str().unwrap().into(),
                ),
            )
        })
        .collect();
    let data = openradio_uls::by_county(&Dir(dir.into()), &state).expect("read ULS tables");
    let out = seed.join("licenses").join(&region);
    fs::create_dir_all(&out).unwrap();
    let (mut files, mut lic, mut freqs) = (0, 0, 0);
    for (name, licenses) in data {
        let key = name.trim_end_matches(" COUNTY").to_string();
        let Some((slug, fips)) = by_name.get(&key) else {
            eprintln!(
                "skipped unmatched ULS county {name:?} ({} licences)",
                licenses.len()
            );
            continue;
        };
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
    eprintln!("wrote {files} county files: {lic} licence entries, {freqs} frequency rows");
}
