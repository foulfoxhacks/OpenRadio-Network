//! Place lookup and map outlines derived from US Census Bureau files by `tools/census/geo.py`
//! (`data/geo`). Read through `Fetch` like the licence files: from disk natively, from the
//! `openradio-data` Worker in production. Every lookup degrades to "no result" if a file is missing.
use crate::licenses::{Fetch, Mem};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, HashMap},
    sync::{Arc, Mutex},
};

/// National state map: SVG path per state code, with a label point for larger states.
#[derive(Debug, Clone, Deserialize)]
pub struct UsMap {
    #[serde(rename = "viewBox")]
    pub view_box: String,
    pub states: BTreeMap<String, MapState>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct MapState {
    pub d: String,
    pub label: Option<[f64; 2]>,
}
/// One state's county outlines keyed by county FIPS code.
#[derive(Debug, Clone, Deserialize)]
pub struct StateMap {
    #[serde(rename = "viewBox")]
    pub view_box: String,
    pub counties: BTreeMap<String, String>,
}
/// A Census place (city, town, village, CDP) and the county holding its internal point.
#[derive(Debug, Clone)]
pub struct Place {
    pub name: String,
    pub state: String,
    pub fips: String,
}

#[derive(Clone)]
pub struct Geo {
    fetch: Arc<dyn Fetch>,
    maps: Arc<Mutex<HashMap<String, Arc<str>>>>,
}
impl Default for Geo {
    fn default() -> Self {
        Self::new(Arc::new(Mem(BTreeMap::new())))
    }
}

/// Lowercase ASCII letters and digits, other runs collapsed to one space (matches geo.py `norm`).
pub fn norm(s: &str) -> String {
    let mut out = String::new();
    for ch in s.chars().flat_map(fold) {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with(' ') && !out.is_empty() {
            out.push(' ');
        }
    }
    out.trim_end().to_string()
}
/// Drops diacritics for the Latin letters used in US place names.
fn fold(c: char) -> Option<char> {
    Some(match c {
        'á' | 'à' | 'â' | 'ä' | 'ã' | 'Á' => 'a',
        'é' | 'è' | 'ê' | 'ë' | 'É' => 'e',
        'í' | 'ì' | 'î' | 'ï' | 'Í' => 'i',
        'ó' | 'ò' | 'ô' | 'ö' | 'õ' | 'Ó' => 'o',
        'ú' | 'ù' | 'û' | 'ü' | 'Ú' => 'u',
        'ñ' | 'Ñ' => 'n',
        'ç' => 'c',
        _ => c,
    })
}

impl Geo {
    pub fn new(fetch: Arc<dyn Fetch>) -> Self {
        Self {
            fetch,
            maps: Arc::new(Mutex::new(HashMap::new())),
        }
    }
    async fn text(&self, path: &str) -> Option<String> {
        self.fetch.get(&format!("geo/{path}")).await
    }
    /// Map files are small and few; keep them per isolate after the first read.
    async fn cached(&self, path: &str) -> Option<Arc<str>> {
        if let Some(v) = self.maps.lock().ok()?.get(path) {
            return Some(v.clone());
        }
        let v: Arc<str> = self.text(path).await?.into();
        self.maps.lock().ok()?.insert(path.into(), v.clone());
        Some(v)
    }
    /// Counties of a five-digit ZIP Code Tabulation Area with each one's share of its land area (%).
    pub async fn zip(&self, zip: &str) -> Option<Vec<(String, f64)>> {
        if zip.len() != 5 || !zip.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let shard: BTreeMap<String, Vec<(String, f64)>> =
            serde_json::from_str(&self.text(&format!("zip/{}.json", &zip[..3])).await?).ok()?;
        shard.get(zip).cloned()
    }
    /// Places whose normalized name starts with `q` (normalized), optionally in one state.
    pub async fn places(&self, q: &str, state: Option<&str>, limit: usize) -> Vec<Place> {
        let n = norm(q);
        if n.len() < 2 {
            return vec![];
        }
        let key: String = n
            .chars()
            .take(2)
            .map(|c| if c == ' ' { '_' } else { c })
            .collect();
        let Some(raw) = self.text(&format!("places/{key}.json")).await else {
            return vec![];
        };
        let rows: Vec<(String, String, String)> = serde_json::from_str(&raw).unwrap_or_default();
        let mut hits: Vec<Place> = rows
            .into_iter()
            .filter(|(name, st, _)| {
                let nn = norm(name);
                (nn == n || nn.starts_with(&format!("{n} "))) && state.is_none_or(|s| s == st)
            })
            .map(|(name, state, fips)| Place { name, state, fips })
            .collect();
        // Incorporated places first, then census-designated places (CDPs); shorter names first.
        let cdp = |p: &Place| p.name.ends_with(" CDP");
        hits.sort_by(|a, b| {
            cdp(a)
                .cmp(&cdp(b))
                .then(a.name.len().cmp(&b.name.len()))
                .then(a.state.cmp(&b.state))
        });
        hits.truncate(limit);
        hits
    }
    pub async fn us_map(&self) -> Option<UsMap> {
        serde_json::from_str(&self.cached("map/us.json").await?).ok()
    }
    /// County outlines for a region code such as `US-OH`.
    pub async fn state_map(&self, region: &str) -> Option<StateMap> {
        let st = region.strip_prefix("US-")?.to_lowercase();
        serde_json::from_str(&self.cached(&format!("map/us-{st}.json")).await?).ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn normalizes_like_the_build_script() {
        assert_eq!(norm("Cañon City"), "canon city");
        assert_eq!(norm("  St. Louis city "), "st louis city");
        assert_eq!(norm("Winston-Salem"), "winston salem");
    }
    #[tokio::test]
    async fn zip_and_place_lookup() {
        let mut m = BTreeMap::new();
        m.insert(
            "geo/zip/432.json".to_string(),
            r#"{"43215":[["39049",100.0]]}"#.to_string(),
        );
        m.insert(
            "geo/places/co.json".to_string(),
            r#"[["Columbus Grove village","OH","39137"],["Columbus city","OH","39049"],["Columbus city","GA","13215"]]"#.to_string(),
        );
        let g = Geo::new(Arc::new(Mem(m)));
        assert_eq!(g.zip("43215").await.unwrap()[0].0, "39049");
        assert!(g.zip("4321").await.is_none());
        let p = g.places("columbus", Some("OH"), 10).await;
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].fips, "39049");
        assert_eq!(g.places("Columbus", None, 10).await.len(), 3);
    }
}
