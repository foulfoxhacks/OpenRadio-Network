//! Loads the directory from `data/seed` and applies source policy. Records whose provenance comes
//! only from sources that may not be redistributed are dropped here, before any route can see them.
use openradio_policy::Registry;
use openradio_types::{AssessmentStatus, Country, County, Provenance, RadioSystem, Region};
use std::path::{Path, PathBuf};

#[derive(Debug, thiserror::Error)]
pub enum LoadError {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("{0}: {1}")]
    Json(String, serde_json::Error),
    #[error("{0}")]
    Invalid(String),
}

pub struct Store {
    pub countries: Vec<Country>,
    pub counties: Vec<County>,
    pub systems: Vec<RadioSystem>,
    pub registry: Registry,
    pub today: String,
    /// Absolute origin for canonical URLs and sitemaps (`OPENRADIO_BASE_URL`).
    pub base_url: String,
    /// Records removed by policy at load time (count only; never served).
    pub withheld: usize,
    /// FCC ULS public-safety licences: counts in memory, detail read on demand (see `licenses`).
    pub lic: crate::licenses::Licences,
}

/// Licence file written by `tools/uls` for one county. Only fields the `fcc-uls` policy permits.
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct CountyLicenses {
    pub source_id: String,
    pub dataset: String,
    pub as_of: String,
    pub county: String,
    pub fips: String,
    pub licenses: Vec<License>,
    /// Region code, from the file's directory (`us-oh` → `US-OH`).
    #[serde(default)]
    pub region: String,
}
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct License {
    pub callsign: String,
    pub licensee: String,
    pub service: String,
    pub trunked: bool,
    pub granted: Option<String>,
    pub expires: Option<String>,
    pub locations: Vec<LicenseLocation>,
    pub frequencies: Vec<LicenseFrequency>,
}
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct LicenseLocation {
    pub number: u32,
    pub city: Option<String>,
    pub lat: Option<f64>,
    pub lon: Option<f64>,
}
#[derive(Debug, Clone, serde::Deserialize, serde::Serialize)]
pub struct LicenseFrequency {
    pub mhz: String,
    pub location: u32,
    #[serde(default)]
    pub class: String,
    #[serde(default)]
    pub emission: Vec<String>,
}

fn json_files(dir: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(dir) {
        for p in rd.flatten().map(|e| e.path()) {
            if p.is_dir() {
                out.extend(json_files(&p))
            } else if p.extension().is_some_and(|x| x == "json") {
                out.push(p)
            }
        }
    }
    out.sort();
    out
}

/// `OH`, `US-OH` and `us-oh` all match region code `US-OH`.
pub fn region_matches(code: &str, q: &str) -> bool {
    code.eq_ignore_ascii_case(q)
        || code
            .rsplit_once('-')
            .is_some_and(|(_, sub)| sub.eq_ignore_ascii_case(q))
}

impl Store {
    pub fn load(data: &Path, today: &str, base_url: &str) -> Result<Self, LoadError> {
        let mut files = Vec::new();
        for p in json_files(data) {
            let s = std::fs::read_to_string(&p)
                .map_err(|e| LoadError::Io(p.display().to_string(), e))?;
            let rel = p
                .strip_prefix(data)
                .unwrap_or(&p)
                .to_string_lossy()
                .replace(std::path::MAIN_SEPARATOR, "/");
            files.push((rel, s));
        }
        let refs: Vec<(&str, &str)> = files
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect();
        let store = Self::from_files(&refs, today, base_url)?;
        // National licence files (`license-data` output) replace the seed's, when present.
        match std::env::var("OPENRADIO_LICENSE_DATA") {
            Ok(dir) if !dir.is_empty() => {
                let dir = PathBuf::from(dir);
                let p = dir.join("licenses/summary.json");
                let raw = std::fs::read_to_string(&p)
                    .map_err(|e| LoadError::Io(p.display().to_string(), e))?;
                let sum = serde_json::from_str(&raw)
                    .map_err(|e| LoadError::Json(p.display().to_string(), e))?;
                Ok(store.with_licences(crate::licenses::Licences::new(
                    sum,
                    std::sync::Arc::new(crate::licenses::Dir(dir)),
                )))
            }
            _ => Ok(store),
        }
    }

    /// Builds the store from `(path relative to the seed root, JSON text)` pairs, e.g. data embedded
    /// in the Worker build. Same layout and checks as [`Store::load`].
    pub fn from_files(
        files: &[(&str, &str)],
        today: &str,
        base_url: &str,
    ) -> Result<Self, LoadError> {
        fn parse<T: serde::de::DeserializeOwned>(p: &str, s: &str) -> Result<T, LoadError> {
            serde_json::from_str(s).map_err(|e| LoadError::Json(p.into(), e))
        }
        #[derive(serde::Deserialize)]
        struct CountyFile {
            counties: Vec<County>,
        }
        let under = |dir: &'static str| files.iter().filter(move |(p, _)| p.starts_with(dir));
        let (rp, raw) = files
            .iter()
            .find(|(p, _)| *p == "sources/registry.json")
            .ok_or_else(|| {
                LoadError::Io(
                    "sources/registry.json".into(),
                    std::io::ErrorKind::NotFound.into(),
                )
            })?;
        let registry = Registry::from_json(raw).map_err(|e| LoadError::Json(rp.to_string(), e))?;
        let countries: Vec<Country> = under("countries/")
            .map(|(p, s)| parse(p, s))
            .collect::<Result<_, _>>()?;
        let mut counties = Vec::new();
        for (p, s) in under("regions/") {
            counties.extend(parse::<CountyFile>(p, s)?.counties)
        }
        let mut systems: Vec<RadioSystem> = under("systems/")
            .map(|(p, s)| parse(p, s))
            .collect::<Result<_, _>>()?;

        let mut store = Store {
            countries,
            counties,
            systems: Vec::new(),
            registry,
            today: today.into(),
            base_url: base_url.trim_end_matches('/').into(),
            withheld: 0,
            lic: Default::default(),
        };
        store.check_references(&systems)?;
        for k in &store.counties {
            let a = &k.assessment;
            if let Some(p) = a
                .sources
                .iter()
                .find(|p| store.registry.get(&p.source_id).is_none())
            {
                return Err(LoadError::Invalid(format!(
                    "{}: unknown source `{}`",
                    k.fips, p.source_id
                )));
            }
            if a.status != AssessmentStatus::NotAssessed && !store.exposable(&a.sources) {
                return Err(LoadError::Invalid(format!(
                    "{}: an assessment needs a publicly exposable source",
                    k.fips
                )));
            }
        }
        for s in &mut systems {
            let before = s.sites.len() + s.talkgroups.len();
            s.sites.retain(|x| store.exposable(&x.provenance));
            s.talkgroups.retain(|x| store.exposable(&x.provenance));
            store.withheld += before - s.sites.len() - s.talkgroups.len();
        }
        let n = systems.len();
        systems.retain(|s| store.exposable(&s.provenance));
        store.withheld += n - systems.len();
        store.systems = systems;
        let mut lic_files = Vec::new();
        for (p, s) in under("licenses/") {
            let mut f: CountyLicenses = parse(p, s)?;
            f.region = p.split('/').nth(1).unwrap_or("").to_uppercase();
            if store.county(&f.region, &f.county).is_none() {
                return Err(LoadError::Invalid(format!(
                    "{p}: unknown county `{}`",
                    f.county
                )));
            }
            if store
                .registry
                .get(&f.source_id)
                .is_some_and(|s| s.publicly_exposable(today))
            {
                lic_files.push(f)
            } else {
                store.withheld += f.licenses.len()
            }
        }
        if !lic_files.is_empty() {
            let (sum, files) = crate::licenses::derive(&lic_files);
            store.lic = crate::licenses::Licences::new(
                sum,
                std::sync::Arc::new(crate::licenses::Mem(files)),
            );
        }
        Ok(store)
    }

    /// Replaces the licence data, e.g. with the national files built by `license-data`.
    pub fn with_licences(mut self, lic: crate::licenses::Licences) -> Self {
        self.lic = lic;
        self
    }

    /// A record is public if at least one observation comes from a publicly exposable source.
    pub fn exposable(&self, prov: &[Provenance]) -> bool {
        prov.iter().any(|p| {
            self.registry
                .get(&p.source_id)
                .is_some_and(|s| s.publicly_exposable(&self.today))
        })
    }

    fn check_references(&self, systems: &[RadioSystem]) -> Result<(), LoadError> {
        let mut errs = Vec::new();
        let mut slugs = std::collections::BTreeSet::new();
        for c in &self.countries {
            if !slugs.insert(format!("country:{}", c.slug)) {
                errs.push(format!("duplicate country slug `{}`", c.slug))
            }
            for r in &c.regions {
                if !slugs.insert(format!("region:{}:{}", c.slug, r.slug)) {
                    errs.push(format!("duplicate region slug `{}`", r.slug))
                }
            }
        }
        for c in &self.counties {
            if self.region(&c.region).is_none() {
                errs.push(format!("county {}: unknown region `{}`", c.fips, c.region))
            }
            if !slugs.insert(format!("county:{}:{}", c.region, c.slug)) {
                errs.push(format!("duplicate county slug `{}`", c.slug))
            }
        }
        for s in systems {
            if !slugs.insert(format!("system:{}", s.slug)) {
                errs.push(format!("duplicate system slug `{}`", s.slug))
            }
            if self.region(&s.region).is_none() {
                errs.push(format!("{}: unknown region `{}`", s.id, s.region))
            }
            let provs = s
                .provenance
                .iter()
                .chain(s.sites.iter().flat_map(|x| &x.provenance))
                .chain(s.talkgroups.iter().flat_map(|x| &x.provenance));
            for p in provs {
                if self.registry.get(&p.source_id).is_none() {
                    errs.push(format!("{}: unknown source `{}`", s.id, p.source_id))
                }
            }
            if s.provenance.is_empty() {
                errs.push(format!("{}: no provenance", s.id))
            }
            for c in s
                .counties
                .iter()
                .chain(s.sites.iter().filter_map(|x| x.county.as_ref()))
                .chain(s.talkgroups.iter().filter_map(|x| x.county.as_ref()))
            {
                if !self
                    .counties
                    .iter()
                    .any(|k| k.region == s.region && k.slug == *c)
                {
                    errs.push(format!("{}: unknown county `{c}`", s.id))
                }
            }
            let mut tgs = std::collections::BTreeSet::new();
            for t in &s.talkgroups {
                if !tgs.insert(t.id) {
                    errs.push(format!("{}: duplicate talkgroup {}", s.id, t.id.get()))
                }
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(LoadError::Invalid(errs.join("\n")))
        }
    }

    pub fn region(&self, code: &str) -> Option<(&Country, &Region)> {
        self.countries
            .iter()
            .flat_map(|c| c.regions.iter().map(move |r| (c, r)))
            .find(|(_, r)| r.code.eq_ignore_ascii_case(code))
    }
    pub fn system(&self, key: &str) -> Option<&RadioSystem> {
        self.systems.iter().find(|s| s.id == key || s.slug == key)
    }
    pub fn county(&self, region: &str, q: &str) -> Option<&County> {
        self.counties
            .iter()
            .find(|c| c.region == region && c.matches(q))
    }

    /// Systems with records specific to a county (a statewide system with no county-level data does not count).
    pub fn systems_in_county<'a>(
        &'a self,
        c: &'a County,
    ) -> impl Iterator<Item = &'a RadioSystem> + 'a {
        self.systems.iter().filter(move |s| {
            s.region == c.region
                && (s.counties.contains(&c.slug)
                    || s.sites
                        .iter()
                        .any(|x| x.county.as_deref() == Some(c.slug.as_str()))
                    || s.talkgroups
                        .iter()
                        .any(|t| t.county.as_deref() == Some(c.slug.as_str())))
        })
    }

    // ---- canonical URLs and indexability (thin-page rules) ----
    pub fn country_path(c: &Country) -> String {
        format!("/countries/{}/", c.slug)
    }
    pub fn region_path(c: &Country, r: &Region) -> String {
        format!("/countries/{}/{}/", c.slug, r.slug)
    }
    pub fn county_path(&self, k: &County) -> String {
        let (c, r) = self.region(&k.region).expect("validated at load");
        format!("/countries/{}/{}/{}/", c.slug, r.slug, k.slug)
    }
    pub fn system_path(s: &RadioSystem) -> String {
        format!("/systems/{}/", s.slug)
    }
    /// A county page is indexable only once it has assessed or county-specific content.
    pub fn county_indexable(&self, c: &County) -> bool {
        c.assessment.status != AssessmentStatus::NotAssessed
            || self.systems_in_county(c).next().is_some()
            || self.lic.county_summary(&c.region, &c.slug).is_some()
    }
    pub fn license_path(callsign: &str) -> String {
        format!("/licenses/{}/", callsign.to_lowercase())
    }
    /// A system page is indexable once it has a description, sites or talkgroups.
    pub fn system_indexable(s: &RadioSystem) -> bool {
        s.description.is_some() || !s.sites.is_empty() || !s.talkgroups.is_empty()
    }
}
