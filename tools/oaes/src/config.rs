//! Loads `.openradio/*.json`.
use crate::{Error, Result, read_json};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    pub task_id_prefix: String,
    pub branch_prefix: String,
    pub worktree_root: String,
    pub max_repair_attempts: u32,
    pub max_parallel_agents: u32,
    pub agent_timeout_minutes: u64,
    pub stale_after_days: i64,
    pub approval_label: String,
    pub execute_label: String,
    pub default_provider: String,
    /// Tried in order when the chosen provider is unavailable (no credentials, cannot start,
    /// authentication or capacity failure). Work already on the task branch is kept.
    #[serde(default)]
    pub fallback_providers: Vec<String>,
    pub providers: BTreeMap<String, Provider>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Provider {
    pub description: String,
    pub command: Vec<String>,
    /// Credential variables; any one of them being set is enough. All are removed from the
    /// environment of quality-gate commands. Accepts a string, a list or null.
    #[serde(default, deserialize_with = "one_or_many")]
    pub secret_env: Vec<String>,
}

fn one_or_many<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum V {
        One(String),
        Many(Vec<String>),
    }
    Ok(match Option::<V>::deserialize(d)? {
        None => vec![],
        Some(V::One(s)) => vec![s],
        Some(V::Many(v)) => v,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub instructions: String,
    /// May write code for a task.
    pub implements: bool,
    /// May act as an independent reviewer (never for work it implemented).
    pub reviews: bool,
    pub paths: Vec<String>,
    pub keywords: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Requirement {
    HumanApproval,
    SecurityReview,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProtectedPath {
    pub glob: String,
    pub reason: String,
    pub requires: Requirement,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Permissions {
    pub operations: BTreeMap<String, String>,
    pub protected_paths: Vec<ProtectedPath>,
    pub restricted_keywords: Vec<String>,
    pub sensitive_keywords: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Gate {
    pub id: String,
    pub name: String,
    pub always: bool,
    pub paths: Vec<String>,
    /// Argument vector; never passed through a shell. Empty for CI-only gates.
    pub command: Vec<String>,
    pub blocking: bool,
    #[serde(default)]
    pub ci_only: bool,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub root: PathBuf,
    pub settings: Settings,
    pub agents: Vec<Agent>,
    pub permissions: Permissions,
    pub gates: Vec<Gate>,
}

impl Config {
    pub fn load(root: &Path) -> Result<Self> {
        let d = root.join(".openradio");
        let c = Config {
            root: root.to_path_buf(),
            settings: read_json(&d.join("config.json"))?,
            agents: read_json(&d.join("agents.json"))?,
            permissions: read_json(&d.join("permissions.json"))?,
            gates: read_json(&d.join("quality-gates.json"))?,
        };
        c.validate()?;
        Ok(c)
    }

    /// Structural checks run by `oaes check` in CI.
    pub fn validate(&self) -> Result<()> {
        let mut errs = Vec::new();
        let s = &self.settings;
        for f in &s.fallback_providers {
            if !s.providers.contains_key(f) {
                errs.push(format!("fallback provider `{f}` is not defined"))
            }
        }
        if !s.providers.contains_key(&s.default_provider) {
            errs.push(format!(
                "default_provider `{}` is not defined",
                s.default_provider
            ))
        }
        if s.max_repair_attempts == 0 || s.max_repair_attempts > 10 {
            errs.push("max_repair_attempts must be 1..=10".into())
        }
        if s.agent_timeout_minutes == 0 || s.agent_timeout_minutes > 360 {
            errs.push("agent_timeout_minutes must be 1..=360".into())
        }
        let mut ids = std::collections::BTreeSet::new();
        for a in &self.agents {
            if !ids.insert(&a.id) {
                errs.push(format!("duplicate agent `{}`", a.id))
            }
            if !self.root.join(&a.instructions).is_file() {
                errs.push(format!(
                    "agent `{}`: missing instructions {}",
                    a.id, a.instructions
                ))
            }
        }
        for want in ["orchestrator", "qa", "security", "seo", "documentation"] {
            if !ids.contains(&want.to_string()) {
                errs.push(format!("required agent `{want}` missing"))
            }
        }
        if !self.agents.iter().any(|a| a.reviews && !a.implements) {
            errs.push("at least one review-only agent is required for independent review".into())
        }
        for g in &self.gates {
            if g.command.is_empty() && !g.ci_only {
                errs.push(format!("gate `{}` has no command", g.id))
            }
        }
        for (op, level) in &self.permissions.operations {
            if ![
                "automatic",
                "bounded",
                "human_approval",
                "explicit_authorization",
                "restricted",
            ]
            .contains(&level.as_str())
            {
                errs.push(format!("operation `{op}`: unknown level `{level}`"))
            }
        }
        for must in [
            "merge",
            "change_licensing",
            "access_production_secrets",
            "publish_live_audio_or_restricted_data",
        ] {
            if self
                .permissions
                .operations
                .get(must)
                .is_none_or(|l| l == "automatic" || l == "bounded")
            {
                errs.push(format!("operation `{must}` must not be automatic"))
            }
        }
        for p in [".openradio/**", ".github/workflows/**", "LICENSE"] {
            if !self.permissions.protected_paths.iter().any(|x| x.glob == p) {
                errs.push(format!("`{p}` must be a protected path"))
            }
        }
        if errs.is_empty() {
            Ok(())
        } else {
            Err(Error::Invalid(errs.join("\n")))
        }
    }

    pub fn agent(&self, id: &str) -> Option<&Agent> {
        self.agents.iter().find(|a| a.id == id)
    }
}
