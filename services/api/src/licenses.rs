//! FCC licence data at national scale. The weekly ULS import writes one file per county; `derive`
//! splits those into small files the site reads one at a time (county pages, callsign and frequency
//! indexes, per-region trunked rows and callsign lists) plus a counts-only `summary.json` that is
//! loaded up front. Files are read through `Fetch`: memory or disk natively, the `openradio-data`
//! static-assets Worker in production.
use crate::store::{CountyLicenses, License};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};

/// Largest serialized county page; bigger counties are split into numbered pages.
const PAGE_BYTES: usize = 250_000;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Summary {
    pub as_of: String,
    /// Keyed `US-OH/adams-county`.
    pub counties: BTreeMap<String, CountySummary>,
}
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CountySummary {
    pub licenses: usize,
    pub frequencies: usize,
    pub trunked: usize,
    pub pages: usize,
}
/// One frequency assignment in the national frequency index.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MhzHit {
    pub mhz: String,
    pub callsign: String,
    pub licensee: String,
    pub service: String,
    pub county: String,
}
/// One trunked licence of a region, for system pages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TrunkedRow {
    pub callsign: String,
    pub licensee: String,
    pub service: String,
    pub counties: Vec<String>,
    pub cities: Vec<String>,
    pub mhz: Vec<String>,
}

pub type Get = Pin<Box<dyn Future<Output = Option<String>> + Send>>;
pub trait Fetch: Send + Sync {
    /// Reads one derived file by its relative path, e.g. `licenses/us-oh/adams-county/1.json`.
    fn get(&self, path: &str) -> Get;
}
pub struct Mem(pub BTreeMap<String, String>);
impl Fetch for Mem {
    fn get(&self, path: &str) -> Get {
        let v = self.0.get(path).cloned();
        Box::pin(async move { v })
    }
}
/// Derived files on disk (native server and the release audit with national data).
pub struct Dir(pub std::path::PathBuf);
impl Fetch for Dir {
    fn get(&self, path: &str) -> Get {
        let v = std::fs::read_to_string(self.0.join(path)).ok();
        Box::pin(async move { v })
    }
}

fn region_dir(region: &str) -> String {
    region.to_lowercase()
}
pub fn key(region: &str, county: &str) -> String {
    format!("{region}/{county}")
}
fn cs_shard(cs: &str) -> String {
    cs.chars().take(3).collect::<String>().to_lowercase()
}
/// Frequency index shard: 25 kHz wide, named by its lower edge.
pub fn mhz_shard(mhz: &str) -> Option<String> {
    let m: f64 = mhz.parse().ok()?;
    Some(format!("{:.3}", (m * 40.0).floor() / 40.0))
}

/// Builds every derived file from county files and returns them with the summary.
pub fn derive(files: &[CountyLicenses]) -> (Summary, BTreeMap<String, String>) {
    let mut out = BTreeMap::new();
    let mut sum = Summary::default();
    let mut cs: BTreeMap<String, BTreeMap<String, Vec<String>>> = BTreeMap::new();
    let mut mhz: BTreeMap<String, Vec<MhzHit>> = BTreeMap::new();
    let mut trunked: BTreeMap<String, BTreeMap<String, TrunkedRow>> = BTreeMap::new();
    let mut calls: BTreeMap<String, std::collections::BTreeSet<String>> = BTreeMap::new();
    let mut listed = std::collections::BTreeSet::new();
    for c in files {
        if c.as_of > sum.as_of {
            sum.as_of = c.as_of.clone()
        }
        let k = key(&c.region, &c.county);
        let rd = region_dir(&c.region);
        // Pages of whole licences, each under PAGE_BYTES where possible.
        let mut pages: Vec<Vec<&License>> = vec![vec![]];
        let mut size = 0;
        for l in &c.licenses {
            let n = serde_json::to_string(l).map_or(0, |s| s.len());
            if size + n > PAGE_BYTES && !pages.last().unwrap().is_empty() {
                pages.push(vec![]);
                size = 0;
            }
            size += n;
            pages.last_mut().unwrap().push(l);
        }
        for (i, p) in pages.iter().enumerate() {
            let page = serde_json::json!({"source_id": c.source_id, "dataset": c.dataset, "as_of": c.as_of, "county": c.county, "fips": c.fips, "region": c.region, "licenses": p});
            out.insert(
                format!("licenses/{rd}/{}/{}.json", c.county, i + 1),
                page.to_string(),
            );
            for l in p {
                cs.entry(cs_shard(&l.callsign))
                    .or_default()
                    .entry(l.callsign.clone())
                    .or_default()
                    .push(format!("{k}#{}", i + 1));
            }
        }
        sum.counties.insert(
            k.clone(),
            CountySummary {
                licenses: c.licenses.len(),
                frequencies: c.licenses.iter().map(|l| l.frequencies.len()).sum(),
                trunked: c.licenses.iter().filter(|l| l.trunked).count(),
                pages: pages.len(),
            },
        );
        for l in &c.licenses {
            // A callsign licensed in several regions is listed in only the first region's sitemap.
            if listed.insert(l.callsign.clone()) {
                calls
                    .entry(rd.clone())
                    .or_default()
                    .insert(l.callsign.clone());
            }
            let distinct: std::collections::BTreeSet<&str> =
                l.frequencies.iter().map(|f| f.mhz.as_str()).collect();
            for m in &distinct {
                if let Some(s) = mhz_shard(m) {
                    mhz.entry(s).or_default().push(MhzHit {
                        mhz: m.to_string(),
                        callsign: l.callsign.clone(),
                        licensee: l.licensee.clone(),
                        service: l.service.clone(),
                        county: k.clone(),
                    })
                }
            }
            if l.trunked {
                let r = trunked
                    .entry(rd.clone())
                    .or_default()
                    .entry(l.callsign.clone())
                    .or_insert_with(|| TrunkedRow {
                        callsign: l.callsign.clone(),
                        licensee: l.licensee.clone(),
                        service: l.service.clone(),
                        counties: vec![],
                        cities: vec![],
                        mhz: vec![],
                    });
                r.counties.push(c.county.clone());
                for x in l.locations.iter().filter_map(|x| x.city.clone()) {
                    if !r.cities.contains(&x) {
                        r.cities.push(x)
                    }
                }
                for m in distinct {
                    if !r.mhz.iter().any(|x| x == m) {
                        r.mhz.push(m.into())
                    }
                }
            }
        }
    }
    for (s, v) in cs {
        out.insert(
            format!("licenses/callsigns/{s}.json"),
            serde_json::to_string(&v).unwrap(),
        );
    }
    for (s, v) in mhz {
        out.insert(
            format!("licenses/mhz/{s}.json"),
            serde_json::to_string(&v).unwrap(),
        );
    }
    for (rd, v) in trunked {
        let rows: Vec<TrunkedRow> = v.into_values().collect();
        out.insert(
            format!("licenses/{rd}/trunked.json"),
            serde_json::to_string(&rows).unwrap(),
        );
    }
    for (rd, v) in calls {
        out.insert(
            format!("licenses/{rd}/callsigns.json"),
            serde_json::to_string(&v).unwrap(),
        );
    }
    out.insert(
        "licenses/summary.json".into(),
        serde_json::to_string(&sum).unwrap(),
    );
    (sum, out)
}

#[derive(Clone)]
pub struct Licences {
    pub summary: Arc<Summary>,
    fetch: Arc<dyn Fetch>,
}
impl Default for Licences {
    fn default() -> Self {
        Self::new(Summary::default(), Arc::new(Mem(BTreeMap::new())))
    }
}
impl Licences {
    pub fn new(summary: Summary, fetch: Arc<dyn Fetch>) -> Self {
        Self {
            summary: Arc::new(summary),
            fetch,
        }
    }
    async fn json<T: serde::de::DeserializeOwned>(&self, path: &str) -> Option<T> {
        serde_json::from_str(&self.fetch.get(path).await?).ok()
    }
    pub fn county_summary(&self, region: &str, county: &str) -> Option<&CountySummary> {
        self.summary
            .counties
            .get(&key(region, county))
            .filter(|c| c.licenses > 0)
    }
    /// One page (1-based) of a county's licences.
    pub async fn county(&self, region: &str, county: &str, page: usize) -> Option<CountyLicenses> {
        let mut c: CountyLicenses = self
            .json(&format!(
                "licenses/{}/{county}/{page}.json",
                region_dir(region)
            ))
            .await?;
        c.region = region.into();
        Some(c)
    }
    /// A licence with sites and frequencies merged across every county page it appears on, and
    /// the county keys (`US-OH/adams-county`) it appears in.
    pub async fn callsign(&self, callsign: &str) -> Option<(License, Vec<String>)> {
        let idx: BTreeMap<String, Vec<String>> = self
            .json(&format!("licenses/callsigns/{}.json", cs_shard(callsign)))
            .await?;
        let refs = idx.get(callsign)?;
        let mut out: Option<License> = None;
        let mut counties = Vec::new();
        for r in refs.iter().take(40) {
            let (k, page) = r.split_once('#')?;
            let (region, county) = k.split_once('/')?;
            let Some(c) = self.county(region, county, page.parse().ok()?).await else {
                continue;
            };
            let Some(l) = c.licenses.into_iter().find(|l| l.callsign == callsign) else {
                continue;
            };
            counties.push(k.to_string());
            let m = out.get_or_insert_with(|| License {
                locations: vec![],
                frequencies: vec![],
                ..l.clone()
            });
            for x in l.locations {
                if !m.locations.iter().any(|y| y.number == x.number) {
                    m.locations.push(x)
                }
            }
            for f in l.frequencies {
                if !m
                    .frequencies
                    .iter()
                    .any(|g| g.mhz == f.mhz && g.location == f.location && g.class == f.class)
                {
                    m.frequencies.push(f)
                }
            }
        }
        let mut m = out?;
        m.locations.sort_by_key(|x| x.number);
        m.frequencies.sort_by(|a, b| {
            a.mhz
                .parse::<f64>()
                .unwrap_or(0.0)
                .total_cmp(&b.mhz.parse().unwrap_or(0.0))
                .then(a.location.cmp(&b.location))
        });
        Some((m, counties))
    }
    /// Assignments on exactly this frequency (canonical MHz string), nationwide.
    pub async fn mhz(&self, mhz: &str) -> Vec<MhzHit> {
        let Some(s) = mhz_shard(mhz) else {
            return vec![];
        };
        let v: Vec<MhzHit> = self
            .json(&format!("licenses/mhz/{s}.json"))
            .await
            .unwrap_or_default();
        v.into_iter().filter(|h| h.mhz == mhz).collect()
    }
    pub async fn trunked(&self, region: &str) -> Vec<TrunkedRow> {
        self.json(&format!("licenses/{}/trunked.json", region_dir(region)))
            .await
            .unwrap_or_default()
    }
    pub async fn callsigns(&self, region: &str) -> Vec<String> {
        self.json(&format!("licenses/{}/callsigns.json", region_dir(region)))
            .await
            .unwrap_or_default()
    }
    /// Regions (codes) with at least one licence.
    pub fn regions(&self) -> std::collections::BTreeSet<&str> {
        self.summary
            .counties
            .iter()
            .filter(|(_, c)| c.licenses > 0)
            .filter_map(|(k, _)| k.split('/').next())
            .collect()
    }
}
