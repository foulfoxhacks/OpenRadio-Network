//! `license-data <in> <out>` — reads the county files `openradio-uls --out <in>` wrote
//! (`<in>/licenses/<region>/<county>.json`) and writes the files the site reads at national scale
//! (`<out>/licenses/...`, see `openradio_api::licenses`). `<out>` is the `openradio-data` Worker's
//! static-assets directory and the `OPENRADIO_LICENSE_DATA` directory for the native server.
use openradio_api::store::CountyLicenses;
use std::{fs, path::PathBuf};

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let (Some(src), Some(out)) = (a.first(), a.get(1)) else {
        eprintln!("usage: license-data <in> <out>");
        std::process::exit(2)
    };
    let mut files = Vec::new();
    for r in fs::read_dir(PathBuf::from(src).join("licenses"))
        .expect("licenses dir")
        .flatten()
    {
        let region = r.file_name().to_string_lossy().to_uppercase();
        for f in fs::read_dir(r.path()).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|x| x == "json") {
                let mut c: CountyLicenses =
                    serde_json::from_str(&fs::read_to_string(f.path()).unwrap())
                        .unwrap_or_else(|e| panic!("{}: {e}", f.path().display()));
                c.region = region.clone();
                files.push(c);
            }
        }
    }
    files.sort_by(|a, b| (&a.region, &a.county).cmp(&(&b.region, &b.county)));
    let (sum, derived) = openradio_api::licenses::derive(&files);
    for (p, body) in &derived {
        let p = PathBuf::from(out).join(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, body).unwrap();
    }
    eprintln!(
        "{} counties, {} licence entries, {} files",
        sum.counties.len(),
        sum.counties.values().map(|c| c.licenses).sum::<usize>(),
        derived.len()
    );
}
