//! Embeds every JSON file under data/seed so the Worker needs no file system. When
//! `OPENRADIO_LICENSE_DATA` names a `license-data` output directory, its counts-only summary is
//! embedded instead of the seed's licence files; the detail is read from the `openradio-data` Worker.
use std::{fs, path::Path};

fn walk(root: &Path, dir: &Path, skip_licenses: bool, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        let rel = p
            .strip_prefix(root)
            .unwrap()
            .to_string_lossy()
            .replace(std::path::MAIN_SEPARATOR, "/");
        if skip_licenses && rel.starts_with("licenses") {
            continue;
        }
        if p.is_dir() {
            walk(root, &p, skip_licenses, out)
        } else if p.extension().is_some_and(|x| x == "json") {
            let abs = fs::canonicalize(&p).unwrap();
            out.push(format!(
                "({rel:?}, include_str!({:?})),",
                abs.to_string_lossy()
            ));
        }
    }
}

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/seed");
    println!("cargo:rerun-if-changed={}", root.display());
    println!("cargo:rerun-if-env-changed=OPENRADIO_LICENSE_DATA");
    let national = std::env::var("OPENRADIO_LICENSE_DATA")
        .ok()
        .filter(|d| !d.is_empty());
    let mut rows = Vec::new();
    walk(&root, &root, national.is_some(), &mut rows);
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").unwrap());
    fs::write(out.join("seed.rs"), format!("&[\n{}\n]", rows.join("\n"))).unwrap();
    let summary = match national {
        Some(d) => {
            let p = fs::canonicalize(Path::new(&d).join("licenses/summary.json"))
                .expect("licence summary");
            println!("cargo:rerun-if-changed={}", p.display());
            format!("Some(include_str!({:?}))", p.to_string_lossy())
        }
        None => "None".into(),
    };
    fs::write(out.join("summary.rs"), summary).unwrap();
}
