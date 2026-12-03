//! Minimal path glob: `**` matches any number of segments, `*` matches within one segment.
pub fn matches(pattern: &str, path: &str) -> bool {
    let p: Vec<&str> = pattern.split('/').collect();
    let s: Vec<&str> = path.trim_start_matches("./").split('/').collect();
    segs(&p, &s)
}
fn segs(p: &[&str], s: &[&str]) -> bool {
    match (p.first(), s.first()) {
        (None, None) => true,
        (Some(&"**"), _) => segs(&p[1..], s) || (!s.is_empty() && segs(p, &s[1..])),
        (Some(a), Some(b)) => seg(a.as_bytes(), b.as_bytes()) && segs(&p[1..], &s[1..]),
        _ => false,
    }
}
fn seg(p: &[u8], s: &[u8]) -> bool {
    match (p.first(), s.first()) {
        (None, None) => true,
        (Some(b'*'), _) => seg(&p[1..], s) || (!s.is_empty() && seg(p, &s[1..])),
        (Some(a), Some(b)) => a == b && seg(&p[1..], &s[1..]),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::matches;
    #[test]
    fn globs() {
        assert!(matches("services/**", "services/api/src/lib.rs"));
        assert!(matches("**/tests/**", "services/api/tests/api.rs"));
        assert!(matches("*.md", "README.md") && !matches("*.md", "docs/x.md"));
        assert!(matches("LICENSE", "LICENSE") && !matches("LICENSE", "LICENSES/DATA.md"));
        assert!(matches(".github/workflows/**", ".github/workflows/ci.yml"));
        assert!(!matches("services/**", "packages/sdrtrunk/src/lib.rs"));
    }
}
