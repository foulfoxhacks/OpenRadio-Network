//! Source acquisition policy engine.
//!
//! Every connector declares a [`SourcePolicy`]. [`SourcePolicy::check`] rejects any source whose
//! declaration is missing, stale, revoked, unauthorized or self-contradictory, and [`Registry::admit`]
//! strips fields the source is not permitted to supply. Public endpoints only ever see records from
//! sources where [`SourcePolicy::publicly_exposable`] is true.
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceClass {
    /// A. Openly reusable public information (government records, open datasets).
    PublicRecord,
    /// B. Licensed third-party API or dataset.
    Licensed,
    /// C. Community contributions by registered users.
    Community,
    /// D. User-authorized private imports.
    UserImport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Acquisition {
    BulkDownload,
    Api,
    ManualTranscription,
    UserSubmission,
    FileUpload,
    /// Declared only so a connector that admits to it is rejected with a clear reason.
    Scrape,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Authorization {
    NotRequired { basis: String },
    Granted { evidence: String, scope: String },
    Pending { note: String },
    Denied { reason: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Redistribution {
    None,
    InternalOnly,
    AttributionRequired,
    Public,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourcePolicy {
    pub id: String,
    pub name: String,
    pub class: SourceClass,
    pub acquisition: Acquisition,
    pub authorization: Authorization,
    pub homepage: Option<String>,
    pub license: Option<String>,
    /// Record fields this source may supply ("*" = any). Anything else is dropped at ingest.
    pub permitted_fields: Vec<String>,
    pub storage_permitted: bool,
    pub redistribution: Redistribution,
    pub retention_days: Option<u32>,
    pub attribution: Option<String>,
    pub rate_limit_per_minute: Option<u32>,
    /// YYYY-MM-DD of the last human policy review.
    pub last_policy_review: String,
    #[serde(default)]
    pub revoked: bool,
    #[serde(default)]
    pub notes: Option<String>,
    /// CI expectation only: "pass" (default) or "reject".
    #[serde(default)]
    pub expect: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PolicyViolation {
    #[error("source is revoked")]
    Revoked,
    #[error("scraping is not a permitted acquisition method")]
    Scraping,
    #[error("authorization pending: {0}")]
    AuthorizationPending(String),
    #[error("authorization denied: {0}")]
    AuthorizationDenied(String),
    #[error("{0:?} sources require an explicit license grant, not `not_required`")]
    LicenseRequired(SourceClass),
    #[error("no permitted fields declared")]
    NoPermittedFields,
    #[error("storage not permitted, so redistribution must be `none`")]
    RedistributionWithoutStorage,
    #[error("attribution is required but no attribution text is declared")]
    MissingAttribution,
    #[error("API sources must declare a rate limit")]
    MissingRateLimit,
    #[error("policy review date `{0}` is not a valid YYYY-MM-DD date")]
    BadReviewDate(String),
    #[error("policy review is stale ({days} days old; max {max})")]
    StaleReview { days: i64, max: i64 },
    #[error("domain `{0}` is on the restricted-source list and needs a granted license on file")]
    RestrictedDomain(String),
    #[error("user imports are private by default and may not be publicly redistributed")]
    PublicUserImport,
}

/// Domains whose published terms forbid reuse without an advance written license
/// (see licensing/third-party-restrictions/README.md). Matched against `homepage`.
pub const RESTRICTED_DOMAINS: &[&str] = &["radioreference.com", "broadcastify.com", "bcfy.io"];
pub const MAX_REVIEW_AGE_DAYS: i64 = 365;

impl SourcePolicy {
    pub fn check(&self, today: &str) -> Result<(), Vec<PolicyViolation>> {
        use PolicyViolation as V;
        let mut v = Vec::new();
        if self.revoked {
            v.push(V::Revoked)
        }
        if self.acquisition == Acquisition::Scrape {
            v.push(V::Scraping)
        }
        match &self.authorization {
            Authorization::Pending { note } => v.push(V::AuthorizationPending(note.clone())),
            Authorization::Denied { reason } => v.push(V::AuthorizationDenied(reason.clone())),
            Authorization::NotRequired { .. } if self.class == SourceClass::Licensed => {
                v.push(V::LicenseRequired(self.class))
            }
            _ => {}
        }
        if let Some(home) = &self.homepage
            && let host = home
                .split("//")
                .nth(1)
                .unwrap_or(home)
                .split('/')
                .next()
                .unwrap_or("")
            && let Some(d) = RESTRICTED_DOMAINS
                .iter()
                .find(|d| host == **d || host.ends_with(&format!(".{d}")))
            && !matches!(self.authorization, Authorization::Granted { .. })
        {
            v.push(V::RestrictedDomain(d.to_string()))
        }
        if self.permitted_fields.is_empty() {
            v.push(V::NoPermittedFields)
        }
        if !self.storage_permitted && self.redistribution != Redistribution::None {
            v.push(V::RedistributionWithoutStorage)
        }
        if self.redistribution == Redistribution::AttributionRequired
            && self.attribution.as_deref().unwrap_or("").trim().is_empty()
        {
            v.push(V::MissingAttribution)
        }
        if self.acquisition == Acquisition::Api && self.rate_limit_per_minute.is_none() {
            v.push(V::MissingRateLimit)
        }
        if self.class == SourceClass::UserImport
            && self.redistribution >= Redistribution::AttributionRequired
        {
            v.push(V::PublicUserImport)
        }
        match (days(&self.last_policy_review), days(today)) {
            (Some(r), Some(t)) if t - r > MAX_REVIEW_AGE_DAYS => v.push(V::StaleReview {
                days: t - r,
                max: MAX_REVIEW_AGE_DAYS,
            }),
            (None, _) => v.push(V::BadReviewDate(self.last_policy_review.clone())),
            _ => {}
        }
        if v.is_empty() { Ok(()) } else { Err(v) }
    }

    /// True only when records from this source may appear on public pages and API responses.
    pub fn publicly_exposable(&self, today: &str) -> bool {
        self.check(today).is_ok()
            && self.storage_permitted
            && self.redistribution >= Redistribution::AttributionRequired
    }
}

/// Days since 1970-01-01 for a YYYY-MM-DD string.
pub fn days(date: &str) -> Option<i64> {
    if date.len() != 10 {
        return None;
    }
    let mut it = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

/// Today's UTC date as YYYY-MM-DD.
pub fn today_utc() -> String {
    date_from_unix(
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as i64)
            .unwrap_or(0),
    )
}

/// UTC calendar date (YYYY-MM-DD) of a Unix timestamp; usable where `SystemTime` is unavailable (Wasm).
pub fn date_from_unix(secs: i64) -> String {
    let z = secs.div_euclid(86_400) + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (
        doy - (153 * mp + 2) / 5 + 1,
        if mp < 10 { mp + 3 } else { mp - 9 },
    );
    format!("{:04}-{m:02}-{d:02}", yoe + era * 400 + i64::from(m <= 2))
}

#[derive(Debug, thiserror::Error)]
pub enum AdmitError {
    #[error("unknown source `{0}`")]
    UnknownSource(String),
    #[error("source `{0}` rejected: {1:?}")]
    Rejected(String, Vec<PolicyViolation>),
    #[error("source `{0}` does not permit storage")]
    StorageForbidden(String),
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Registry {
    pub sources: BTreeMap<String, SourcePolicy>,
}

impl Registry {
    pub fn from_json(s: &str) -> serde_json::Result<Self> {
        let list: Vec<SourcePolicy> = serde_json::from_str(s)?;
        Ok(Self {
            sources: list.into_iter().map(|p| (p.id.clone(), p)).collect(),
        })
    }
    pub fn get(&self, id: &str) -> Option<&SourcePolicy> {
        self.sources.get(id)
    }

    /// Ingestion gate: reject disallowed sources, then keep only permitted fields.
    pub fn admit(
        &self,
        source_id: &str,
        record: Map<String, Value>,
        today: &str,
    ) -> Result<(Map<String, Value>, Vec<String>), AdmitError> {
        let p = self
            .get(source_id)
            .ok_or_else(|| AdmitError::UnknownSource(source_id.into()))?;
        p.check(today)
            .map_err(|v| AdmitError::Rejected(source_id.into(), v))?;
        if !p.storage_permitted {
            return Err(AdmitError::StorageForbidden(source_id.into()));
        }
        let (mut kept, mut dropped) = (Map::new(), Vec::new());
        for (k, val) in record {
            if p.permitted_fields.iter().any(|f| f == &k || f == "*") {
                kept.insert(k, val);
            } else {
                dropped.push(k)
            }
        }
        Ok((kept, dropped))
    }

    pub fn report(&self, today: &str) -> Vec<(String, Result<(), Vec<PolicyViolation>>, bool)> {
        self.sources
            .values()
            .map(|p| (p.id.clone(), p.check(today), p.publicly_exposable(today)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const TODAY: &str = "2026-12-03";

    fn base() -> SourcePolicy {
        SourcePolicy {
            id: "fcc-uls".into(),
            name: "FCC ULS".into(),
            class: SourceClass::PublicRecord,
            acquisition: Acquisition::BulkDownload,
            authorization: Authorization::NotRequired {
                basis: "US government record".into(),
            },
            homepage: Some("https://www.fcc.gov/uls".into()),
            license: Some("Public record".into()),
            permitted_fields: vec!["callsign".into(), "frequency".into()],
            storage_permitted: true,
            redistribution: Redistribution::AttributionRequired,
            retention_days: None,
            attribution: Some("Source: FCC ULS".into()),
            rate_limit_per_minute: None,
            last_policy_review: TODAY.into(),
            revoked: false,
            notes: None,
            expect: None,
        }
    }

    #[test]
    fn valid_public_record_passes() {
        assert!(base().check(TODAY).is_ok());
        assert!(base().publicly_exposable(TODAY));
    }

    #[test]
    fn scraping_and_revocation_rejected() {
        let mut p = base();
        p.acquisition = Acquisition::Scrape;
        p.revoked = true;
        let e = p.check(TODAY).unwrap_err();
        assert!(e.contains(&PolicyViolation::Scraping) && e.contains(&PolicyViolation::Revoked));
    }

    #[test]
    fn restricted_domain_needs_granted_license() {
        let mut p = base();
        p.class = SourceClass::Licensed;
        p.acquisition = Acquisition::Api;
        p.rate_limit_per_minute = Some(10);
        p.homepage = Some("https://api.radioreference.com/soap".into());
        p.authorization = Authorization::Pending {
            note: "no agreement".into(),
        };
        assert!(p.check(TODAY).unwrap_err().iter().any(
            |v| matches!(v, PolicyViolation::RestrictedDomain(d) if d == "radioreference.com")
        ));
        p.authorization = Authorization::Granted {
            evidence: "licensing/source-register/rr.md".into(),
            scope: "internal".into(),
        };
        p.redistribution = Redistribution::InternalOnly;
        assert!(p.check(TODAY).is_ok());
        assert!(
            !p.publicly_exposable(TODAY),
            "internal-only data must never be public"
        );
    }

    #[test]
    fn lookalike_domain_is_not_restricted() {
        let mut p = base();
        p.homepage = Some("https://notradioreference.com.example.org/".into());
        assert!(p.check(TODAY).is_ok());
    }

    #[test]
    fn licensed_source_cannot_claim_not_required() {
        let mut p = base();
        p.class = SourceClass::Licensed;
        assert!(
            p.check(TODAY)
                .unwrap_err()
                .contains(&PolicyViolation::LicenseRequired(SourceClass::Licensed))
        );
    }

    #[test]
    fn user_imports_stay_private() {
        let mut p = base();
        p.class = SourceClass::UserImport;
        p.redistribution = Redistribution::Public;
        assert!(
            p.check(TODAY)
                .unwrap_err()
                .contains(&PolicyViolation::PublicUserImport)
        );
    }

    #[test]
    fn stale_or_bad_review_rejected() {
        let mut p = base();
        p.last_policy_review = "2025-01-01".into();
        assert!(matches!(
            p.check(TODAY).unwrap_err()[0],
            PolicyViolation::StaleReview { .. }
        ));
        p.last_policy_review = "2026-13-01".into();
        assert!(matches!(
            p.check(TODAY).unwrap_err()[0],
            PolicyViolation::BadReviewDate(_)
        ));
    }

    #[test]
    fn day_math() {
        assert_eq!(days("1970-01-01"), Some(0));
        assert_eq!(
            days("2026-12-03").unwrap() - days("2025-12-03").unwrap(),
            365
        );
        assert_eq!(
            days(&today_utc()).map(|d| d > days("2026-01-01").unwrap()),
            Some(true)
        );
    }

    #[test]
    fn admit_strips_unpermitted_fields() {
        let reg = Registry {
            sources: [("fcc-uls".to_string(), base())].into(),
        };
        let rec = json!({"callsign": "WQXX000", "frequency": "851.0125", "licensee_email": "x@y"})
            .as_object()
            .unwrap()
            .clone();
        let (kept, dropped) = reg.admit("fcc-uls", rec, TODAY).unwrap();
        assert_eq!(
            (kept.len(), dropped),
            (2, vec!["licensee_email".to_string()])
        );
        assert!(matches!(
            reg.admit("nope", Map::new(), TODAY),
            Err(AdmitError::UnknownSource(_))
        ));
    }
}
