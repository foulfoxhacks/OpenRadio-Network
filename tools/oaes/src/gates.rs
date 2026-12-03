//! Which quality gates and approvals a set of changed files requires.
use crate::config::{Config, Gate, Requirement};
use crate::glob::matches;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ProtectedHit {
    pub path: String,
    pub reason: String,
    pub requires: Requirement,
}

#[derive(Debug, Serialize)]
pub struct Plan {
    pub gates: Vec<String>,
    pub ci_only: Vec<String>,
    pub protected: Vec<ProtectedHit>,
    pub needs_human_approval: bool,
    pub needs_security_review: bool,
    pub approved: bool,
}

pub fn required_gates<'a>(cfg: &'a Config, files: &[String]) -> Vec<&'a Gate> {
    cfg.gates
        .iter()
        .filter(|g| g.always || files.iter().any(|f| g.paths.iter().any(|p| matches(p, f))))
        .collect()
}

pub fn plan(cfg: &Config, files: &[String], labels: &[String]) -> Plan {
    let gates = required_gates(cfg, files);
    let protected: Vec<ProtectedHit> = files
        .iter()
        .filter_map(|f| {
            cfg.permissions
                .protected_paths
                .iter()
                .find(|p| matches(&p.glob, f))
                .map(|p| ProtectedHit {
                    path: f.clone(),
                    reason: p.reason.clone(),
                    requires: p.requires,
                })
        })
        .collect();
    let approved = labels.contains(&cfg.settings.approval_label);
    Plan {
        gates: gates
            .iter()
            .filter(|g| !g.ci_only)
            .map(|g| g.id.clone())
            .collect(),
        ci_only: gates
            .iter()
            .filter(|g| g.ci_only)
            .map(|g| g.id.clone())
            .collect(),
        needs_human_approval: !protected.is_empty(),
        needs_security_review: protected
            .iter()
            .any(|p| p.requires == Requirement::SecurityReview),
        protected,
        approved,
    }
}
