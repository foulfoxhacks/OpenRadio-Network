//! Task record and lifecycle state machine.
use crate::{Error, Result};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Received,
    Analyzing,
    Specified,
    Queued,
    Executing,
    Verifying,
    AwaitingApproval,
    Integrated,
    Reported,
    Blocked,
}

impl Status {
    pub const ALL: [Status; 10] = [
        Self::Received,
        Self::Analyzing,
        Self::Specified,
        Self::Queued,
        Self::Executing,
        Self::Verifying,
        Self::AwaitingApproval,
        Self::Integrated,
        Self::Reported,
        Self::Blocked,
    ];
    pub fn label(self) -> String {
        format!(
            "oaes:status/{}",
            serde_json::to_value(self).unwrap().as_str().unwrap()
        )
    }
    pub fn from_label(l: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.label() == l)
    }
    /// Allowed next states. Failures go back to an earlier stage or to Blocked; nothing is discarded.
    pub fn next(self) -> &'static [Status] {
        use Status::*;
        match self {
            Received => &[Analyzing, Blocked],
            Analyzing => &[Specified, Blocked],
            Specified => &[Queued, Analyzing, Blocked],
            Queued => &[Executing, Blocked],
            Executing => &[Verifying, Queued, Blocked],
            Verifying => &[AwaitingApproval, Executing, Blocked],
            AwaitingApproval => &[Integrated, Executing, Blocked],
            Integrated => &[Reported],
            Reported => &[],
            Blocked => &[Analyzing, Queued],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Category {
    Feature,
    Bug,
    DataCorrection,
    Security,
    Documentation,
    Maintenance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SecurityClass {
    Standard,
    Sensitive,
    Restricted,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub kind: String,
    pub reference: String,
    pub author: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Event {
    pub at: String,
    pub from: Option<Status>,
    pub to: Status,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Task {
    pub id: String,
    pub title: String,
    /// The request exactly as received. Never rewritten.
    pub original_prompt: String,
    pub source: Source,
    pub category: Category,
    pub priority: String,
    pub objective: String,
    pub components: Vec<String>,
    pub agents: Vec<String>,
    pub reviewers: Vec<String>,
    pub dependencies: Vec<String>,
    pub acceptance_criteria: Vec<String>,
    pub tests_required: Vec<String>,
    pub security_classification: SecurityClass,
    pub requires_human_approval: bool,
    pub approval_reasons: Vec<String>,
    pub possible_duplicates: Vec<String>,
    pub conflicts_with: Vec<String>,
    pub status: Status,
    pub branch: String,
    pub pull_request: Option<String>,
    pub repair_attempts: u32,
    pub history: Vec<Event>,
}

impl Task {
    pub fn transition(&mut self, to: Status, note: &str, at: &str, max_repairs: u32) -> Result<()> {
        if !self.status.next().contains(&to) {
            return Err(Error::Transition {
                from: self.status,
                to,
            });
        }
        if self.status == Status::Verifying && to == Status::Executing {
            if self.repair_attempts >= max_repairs {
                return Err(Error::RepairLimit(self.repair_attempts));
            }
            self.repair_attempts += 1;
        }
        self.history.push(Event {
            at: at.into(),
            from: Some(self.status),
            to,
            note: note.into(),
        });
        self.status = to;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classify::{Intake, intake};

    fn task() -> Task {
        let cfg = crate::config::Config::load(
            &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../.."),
        )
        .unwrap();
        intake(
            &cfg,
            Intake {
                number: Some(7),
                title: "Add a test".into(),
                body: "x".into(),
                author: None,
                labels: vec![],
                url: None,
            },
            &[],
            "2026-12-03",
        )
    }

    #[test]
    fn lifecycle_and_repair_limit() {
        let mut t = task();
        for s in [
            Status::Analyzing,
            Status::Specified,
            Status::Queued,
            Status::Executing,
            Status::Verifying,
        ] {
            t.transition(s, "", "d", 2).unwrap()
        }
        assert!(
            matches!(
                t.transition(Status::Integrated, "", "d", 2),
                Err(Error::Transition { .. })
            ),
            "cannot skip approval"
        );
        for _ in 0..2 {
            t.transition(Status::Executing, "repair", "d", 2).unwrap();
            t.transition(Status::Verifying, "", "d", 2).unwrap();
        }
        assert!(matches!(
            t.transition(Status::Executing, "", "d", 2),
            Err(Error::RepairLimit(2))
        ));
        t.transition(Status::Blocked, "limit", "d", 2).unwrap();
        t.transition(Status::Queued, "unblocked", "d", 2).unwrap();
        assert_eq!(
            t.history.len(),
            3 + 11,
            "intake events plus every move are recorded"
        );
    }

    #[test]
    fn labels_round_trip() {
        for s in Status::ALL {
            assert_eq!(Status::from_label(&s.label()), Some(s))
        }
    }

    #[test]
    fn schema_matches_struct() {
        let schema: serde_json::Value =
            serde_json::from_str(include_str!("../../../.openradio/task-schema.json")).unwrap();
        let fields: Vec<String> = serde_json::to_value(task())
            .unwrap()
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let mut req: Vec<String> = schema["required"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        let mut props: Vec<String> = schema["properties"]
            .as_object()
            .unwrap()
            .keys()
            .cloned()
            .collect();
        let mut f = fields.clone();
        f.sort();
        req.sort();
        props.sort();
        assert_eq!(
            (f.clone(), f),
            (req, props),
            "task-schema.json must list exactly the Task fields"
        );
        let states: Vec<String> = schema["properties"]["status"]["enum"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_str().unwrap().to_string())
            .collect();
        assert_eq!(states.len(), Status::ALL.len());
    }
}
