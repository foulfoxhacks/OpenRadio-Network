//! OpenRadio Autonomous Engineering System (OAES).
//!
//! Deterministic, provider-neutral orchestration plumbing. No LLM runs inside this crate: it turns
//! prompts into structured tasks, enforces the task lifecycle, decides which quality gates and
//! approvals a change needs, runs a configured coding agent in an isolated git worktree with
//! bounded repair loops, and renders reports. GitHub Actions call it; so can a maintainer locally.
pub mod adapter;
pub mod classify;
pub mod config;
pub mod gates;
pub mod glob;
pub mod report;
pub mod task;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{0}: {1}")]
    Io(String, std::io::Error),
    #[error("{0}: {1}")]
    Json(String, serde_json::Error),
    #[error("invalid transition {from:?} -> {to:?}")]
    Transition {
        from: task::Status,
        to: task::Status,
    },
    #[error("repair limit reached ({0} attempts); task must move to blocked")]
    RepairLimit(u32),
    #[error("{0}")]
    Invalid(String),
}
pub type Result<T> = std::result::Result<T, Error>;

pub(crate) fn read_json<T: serde::de::DeserializeOwned>(p: &std::path::Path) -> Result<T> {
    let s = std::fs::read_to_string(p).map_err(|e| Error::Io(p.display().to_string(), e))?;
    serde_json::from_str(&s).map_err(|e| Error::Json(p.display().to_string(), e))
}
