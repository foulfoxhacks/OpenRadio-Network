//! Shared county-coverage queries for the public API and directory.
use crate::{Filter, Store, region_matches};
use openradio_types::{AssessmentStatus, County};
use serde::Deserialize;

pub const INVENTORY_SOURCE: &str = "census-tiger";

#[derive(Clone, Copy, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub(crate) enum StatusFilter {
    #[default]
    All,
    Assessed,
    InProgress,
    NotAssessed,
}

impl StatusFilter {
    pub const OPTIONS: [(Self, &str, &str); 4] = [
        (Self::All, "all", "All statuses"),
        (Self::Assessed, "assessed", "Assessed"),
        (Self::InProgress, "in_progress", "In progress"),
        (Self::NotAssessed, "not_assessed", "Not assessed"),
    ];

    pub fn key(self) -> &'static str {
        Self::OPTIONS.iter().find(|(s, _, _)| *s == self).unwrap().1
    }

    fn matches(self, value: AssessmentStatus) -> bool {
        matches!(
            (self, value),
            (Self::All, _)
                | (Self::Assessed, AssessmentStatus::Assessed)
                | (Self::InProgress, AssessmentStatus::InProgress)
                | (Self::NotAssessed, AssessmentStatus::NotAssessed)
        )
    }
}

pub(crate) fn counties<'a>(
    st: &'a Store,
    region: Option<&str>,
    q: Option<&str>,
    status: StatusFilter,
) -> Vec<&'a County> {
    let q = q.unwrap_or_default().trim().to_lowercase();
    let mut rows: Vec<_> = st
        .counties
        .iter()
        .filter(|k| region.is_none_or(|r| region_matches(&k.region, r)))
        .filter(|k| status.matches(k.assessment.status))
        .filter(|k| {
            q.is_empty() || k.display_name().to_lowercase().contains(&q) || k.fips.starts_with(&q)
        })
        .collect();
    rows.sort_unstable_by(|a, b| (&a.region, &a.name, &a.slug).cmp(&(&b.region, &b.name, &b.slug)));
    rows
}

#[derive(Deserialize)]
pub(crate) struct CoverageFilter {
    region: Option<String>,
    state: Option<String>,
    q: Option<String>,
    #[serde(default)]
    status: StatusFilter,
    limit: Option<usize>,
    offset: Option<usize>,
}

pub(crate) async fn api(
    axum::extract::State(st): axum::extract::State<crate::AppState>,
    axum::extract::Query(f): axum::extract::Query<CoverageFilter>,
) -> axum::Json<serde_json::Value> {
    use serde_json::json;
    let region = f
        .region
        .as_deref()
        .or(f.state.as_deref())
        .filter(|r| !r.is_empty());
    let rows = counties(&st, region, f.q.as_deref(), f.status);
    let source = st.registry.get(INVENTORY_SOURCE);
    let items = rows
        .into_iter()
        .map(|k| {
            json!({
                "county": k,
                "url": st.county_path(k),
                "documented_systems": st.systems_in_county(k).count(),
                "inventory_source": source.map(|s| s.id.as_str())
            })
        })
        .collect();
    let pagination = Filter {
        limit: f.limit,
        offset: f.offset,
        ..Filter::default()
    };
    crate::page(&st, items, &pagination, &[INVENTORY_SOURCE])
}
