//! Embeds every JSON file under data/seed so the Worker needs no file system.
use std::{fs, path::Path};

fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
    let mut entries: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            walk(root, &p, out)
        } else if p.extension().is_some_and(|x| x == "json") {
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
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
    let mut rows = Vec::new();
    walk(&root, &root, &mut rows);
    let out = Path::new(&std::env::var("OUT_DIR").unwrap()).join("seed.rs");
    fs::write(out, format!("&[\n{}\n]", rows.join("\n"))).unwrap();
}
