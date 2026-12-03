//! Status report / dashboard data from the task registry (GitHub issues labelled `oaes`), and
//! validation of agent handoff reports.
use crate::task::Status;
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Issue {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub state: String,
    #[serde(default)]
    pub labels: Vec<crate::classify::Label>,
    #[serde(default)]
    pub updated_at: String,
    #[serde(default)]
    pub url: String,
}

pub fn status_of(i: &Issue) -> Option<Status> {
    i.labels.iter().find_map(|l| Status::from_label(&l.name))
}

/// Markdown status report. `today` is YYYY-MM-DD; tasks idle longer than `stale_days` in an
/// active state are flagged.
pub fn render(issues: &[Issue], today: &str, stale_days: i64) -> String {
    let mut by: BTreeMap<Status, Vec<&Issue>> = BTreeMap::new();
    let mut untracked = Vec::new();
    for i in issues {
        match status_of(i) {
            Some(s) => by.entry(s).or_default().push(i),
            None => untracked.push(i),
        }
    }
    let days = |d: &str| crate::report::days(d.get(..10).unwrap_or(""));
    let now = days(today).unwrap_or(0);
    let active = [
        Status::Queued,
        Status::Executing,
        Status::Verifying,
        Status::AwaitingApproval,
    ];
    let stale: Vec<&&Issue> = by
        .iter()
        .filter(|(s, _)| active.contains(s))
        .flat_map(|(_, v)| v)
        .filter(|i| days(&i.updated_at).is_some_and(|d| now - d > stale_days))
        .collect();
    let mut s = format!("# OAES status report — {today}\n\n| State | Tasks |\n|---|---|\n");
    for st in Status::ALL {
        s.push_str(&format!(
            "| `{}` | {} |\n",
            st.label(),
            by.get(&st).map_or(0, Vec::len)
        ))
    }
    s.push_str(&format!(
        "| untracked (`oaes` without status) | {} |\n\n",
        untracked.len()
    ));
    s.push_str(&format!(
        "## Stale tasks (no update in {stale_days}+ days)\n\n"
    ));
    if stale.is_empty() {
        s.push_str("None.\n\n")
    } else {
        for i in &stale {
            s.push_str(&format!(
                "- #{} {} (updated {})\n",
                i.number,
                i.title,
                i.updated_at.get(..10).unwrap_or("")
            ))
        }
        s.push('\n')
    }
    for (st, v) in &by {
        s.push_str(&format!("## `{}`\n\n", st.label()));
        for i in v {
            s.push_str(&format!("- [#{}]({}) {}\n", i.number, i.url, i.title))
        }
        s.push('\n');
    }
    s
}

pub fn days(date: &str) -> Option<i64> {
    if date.len() != 10 {
        return None;
    }
    let mut it = date.splitn(3, '-').map(|p| p.parse::<i64>().ok());
    let (y, m, d) = (it.next()??, it.next()??, it.next()??);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    Some(era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468)
}

/// Headings every agent handoff report must contain (case-insensitive `## ` headings).
pub const HANDOFF_SECTIONS: [&str; 12] = [
    "Task ID",
    "Agent role",
    "Objective",
    "Repository inspection findings",
    "Files created or modified",
    "Implementation details",
    "Commands executed",
    "Tests and actual results",
    "Failures and unresolved issues",
    "Security and licensing observations",
    "Follow-up work",
    "Recommended next agent",
];

pub fn missing_handoff_sections(md: &str) -> Vec<&'static str> {
    let heads: Vec<String> = md
        .lines()
        .filter_map(|l| l.strip_prefix("## "))
        .map(|h| h.trim().to_lowercase())
        .collect();
    HANDOFF_SECTIONS
        .iter()
        .copied()
        .filter(|s| !heads.iter().any(|h| h == &s.to_lowercase()))
        .collect()
}
