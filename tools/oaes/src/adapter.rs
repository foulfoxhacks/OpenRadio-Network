//! Provider-neutral agent execution.
//!
//! [`AgentAdapter`] is the interface every coding-agent provider implements. [`CommandAdapter`]
//! drives any CLI agent that reads a prompt on stdin and edits files in its working directory
//! (Claude Code, a self-hosted agent, a local model wrapper). [`run_task`] owns the loop:
//! isolated worktree -> agent -> collect changes -> quality gates -> bounded repair -> commit.
//! Agents never push, merge or approve; the workflow pushes the branch and a human merges.
use crate::config::{Config, Gate, Provider};
use crate::gates::required_gates;
use crate::task::{Status, Task};
use crate::{Error, Result};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize)]
pub struct CmdOut {
    pub argv: Vec<String>,
    pub code: Option<i32>,
    pub timed_out: bool,
    pub output_tail: String,
    pub seconds: f64,
}
impl CmdOut {
    pub fn ok(&self) -> bool {
        self.code == Some(0) && !self.timed_out
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct GateResult {
    pub gate: String,
    pub blocking: bool,
    pub result: CmdOut,
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub dir: PathBuf,
    pub branch: String,
}

pub trait AgentAdapter {
    fn name(&self) -> &str;
    /// Snapshot of repository state the agent starts from (recorded in the run log).
    fn inspect_repository(&mut self, ws: &Workspace) -> Result<String>;
    /// Hand the task prompt to the provider.
    fn submit_task(&mut self, task: &Task, prompt: &str, ws: &Workspace) -> Result<()>;
    /// Run the submitted task to completion or timeout.
    fn execute_plan(&mut self, ws: &Workspace, timeout: Duration) -> Result<CmdOut>;
    fn collect_changes(&self, ws: &Workspace) -> Result<Vec<String>>;
    fn collect_test_results(
        &self,
        ws: &Workspace,
        gates: &[&Gate],
        timeout: Duration,
    ) -> Vec<GateResult>;
    fn cancel_task(&mut self) -> Result<()>;
    fn report_completion(&self, task: &Task, run: &RunLog) -> String;
}

/// Run `argv` (no shell) in `dir`, optionally feeding stdin, killing it after `timeout`.
pub fn run_cmd(
    argv: &[String],
    dir: &Path,
    stdin: Option<&str>,
    timeout: Duration,
    scrub_env: &[String],
) -> CmdOut {
    let start = Instant::now();
    let mut out = CmdOut {
        argv: argv.to_vec(),
        code: None,
        timed_out: false,
        output_tail: String::new(),
        seconds: 0.0,
    };
    let Some((prog, args)) = argv.split_first() else {
        out.output_tail = "empty command".into();
        return out;
    };
    let mut cmd = Command::new(prog);
    cmd.args(args)
        .current_dir(dir)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    for k in scrub_env {
        cmd.env_remove(k);
    }
    let mut child: Child = match cmd.spawn() {
        Ok(c) => c,
        Err(e) => {
            out.output_tail = format!("failed to start `{prog}`: {e}");
            return out;
        }
    };
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        let _ = pipe.write_all(text.as_bytes());
    }
    let readers: Vec<_> = [
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn Read + Send>),
    ]
    .into_iter()
    .flatten()
    .map(|mut p| {
        std::thread::spawn(move || {
            let mut s = Vec::new();
            let _ = p.read_to_end(&mut s);
            s
        })
    })
    .collect();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                out.code = status.code();
                break;
            }
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                let _ = child.wait();
                out.timed_out = true;
                break;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(100)),
            Err(e) => {
                out.output_tail = e.to_string();
                break;
            }
        }
    }
    let mut all = String::new();
    for r in readers {
        all.push_str(&String::from_utf8_lossy(&r.join().unwrap_or_default()))
    }
    let tail: String = all
        .chars()
        .rev()
        .take(6000)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    out.output_tail = tail;
    out.seconds = start.elapsed().as_secs_f64();
    out
}

fn git(dir: &Path, args: &[&str]) -> CmdOut {
    run_cmd(
        &std::iter::once("git")
            .chain(args.iter().copied())
            .map(String::from)
            .collect::<Vec<_>>(),
        dir,
        None,
        Duration::from_secs(120),
        &[],
    )
}

pub struct CommandAdapter {
    pub provider_name: String,
    pub provider: Provider,
    prompt: Option<String>,
}

impl CommandAdapter {
    pub fn new(name: &str, provider: Provider) -> Self {
        Self {
            provider_name: name.into(),
            provider,
            prompt: None,
        }
    }
    fn scrub(&self) -> Vec<String> {
        self.provider.secret_env.clone()
    }
}

impl AgentAdapter for CommandAdapter {
    fn name(&self) -> &str {
        &self.provider_name
    }
    fn inspect_repository(&mut self, ws: &Workspace) -> Result<String> {
        let head = git(&ws.dir, &["log", "-1", "--format=%H %s"]);
        Ok(format!(
            "branch {} at {}",
            ws.branch,
            head.output_tail.trim()
        ))
    }
    fn submit_task(&mut self, _task: &Task, prompt: &str, _ws: &Workspace) -> Result<()> {
        let env = &self.provider.secret_env;
        if !env.is_empty()
            && !env
                .iter()
                .any(|k| std::env::var_os(k).is_some_and(|v| !v.is_empty()))
        {
            return Err(Error::Invalid(format!(
                "provider `{}` needs one of these credentials, none is configured: {}",
                self.provider_name,
                env.join(", ")
            )));
        }
        self.prompt = Some(prompt.to_string());
        Ok(())
    }
    fn execute_plan(&mut self, ws: &Workspace, timeout: Duration) -> Result<CmdOut> {
        let prompt = self
            .prompt
            .take()
            .ok_or_else(|| Error::Invalid("execute_plan before submit_task".into()))?;
        Ok(run_cmd(
            &self.provider.command,
            &ws.dir,
            Some(&prompt),
            timeout,
            &[],
        ))
    }
    fn collect_changes(&self, ws: &Workspace) -> Result<Vec<String>> {
        let s = git(&ws.dir, &["status", "--porcelain", "--untracked-files=all"]);
        if !s.ok() {
            return Err(Error::Invalid(format!(
                "git status failed: {}",
                s.output_tail
            )));
        }
        Ok(s.output_tail
            .lines()
            .filter(|l| l.len() > 3)
            .map(|l| {
                l[3..]
                    .trim()
                    .trim_matches('"')
                    .rsplit(" -> ")
                    .next()
                    .unwrap_or("")
                    .to_string()
            })
            .collect())
    }
    fn collect_test_results(
        &self,
        ws: &Workspace,
        gates: &[&Gate],
        timeout: Duration,
    ) -> Vec<GateResult> {
        // Secrets are removed from the environment of build and test commands.
        gates
            .iter()
            .filter(|g| !g.ci_only)
            .map(|g| GateResult {
                gate: g.id.clone(),
                blocking: g.blocking,
                result: run_cmd(&g.command, &ws.dir, None, timeout, &self.scrub()),
            })
            .collect()
    }
    fn cancel_task(&mut self) -> Result<()> {
        self.prompt = None;
        Ok(())
    }
    fn report_completion(&self, task: &Task, run: &RunLog) -> String {
        run.to_markdown(task, self.name())
    }
}

/// Failures that are the provider's, not the task's: the agent could not start, could not
/// authenticate, or had no capacity. They never consume a repair attempt.
pub fn provider_unavailable(out: &CmdOut) -> Option<String> {
    if out.ok() || out.timed_out {
        return None;
    }
    if out.code.is_none() {
        return Some(
            out.output_tail
                .lines()
                .next()
                .unwrap_or("agent did not start")
                .into(),
        );
    }
    const MARKERS: [&str; 8] = [
        "authentication_error",
        "permission_error",
        "invalid api key",
        "invalid x-api-key",
        "credit balance is too low",
        "overloaded_error",
        "rate_limit_error",
        "not_found_error: model",
    ];
    let t = out.output_tail.to_lowercase();
    MARKERS
        .iter()
        .find(|m| t.contains(*m))
        .map(|m| format!("provider reported `{m}`"))
}

/// Tries providers in order: one without credentials is skipped, and one that turns out to be
/// unavailable while running hands the same prompt to the next. Provider-independent by design.
pub struct ChainAdapter {
    links: Vec<CommandAdapter>,
    cur: usize,
    task: Option<Task>,
    prompt: Option<String>,
    /// Why each skipped provider was skipped (recorded in the run log).
    pub skipped: Vec<String>,
}

impl ChainAdapter {
    pub fn new(links: Vec<CommandAdapter>) -> Self {
        Self {
            links,
            cur: 0,
            task: None,
            prompt: None,
            skipped: vec![],
        }
    }
    fn advance(&mut self, ws: &Workspace) -> bool {
        let (Some(task), Some(prompt)) = (self.task.clone(), self.prompt.clone()) else {
            return false;
        };
        while self.cur + 1 < self.links.len() {
            self.cur += 1;
            match self.links[self.cur].submit_task(&task, &prompt, ws) {
                Ok(()) => return true,
                Err(e) => self.skipped.push(e.to_string()),
            }
        }
        false
    }
}

impl AgentAdapter for ChainAdapter {
    fn name(&self) -> &str {
        self.links.get(self.cur).map_or("none", |l| l.name())
    }
    fn inspect_repository(&mut self, ws: &Workspace) -> Result<String> {
        self.links[self.cur].inspect_repository(ws)
    }
    fn submit_task(&mut self, task: &Task, prompt: &str, ws: &Workspace) -> Result<()> {
        self.task = Some(task.clone());
        self.prompt = Some(prompt.into());
        match self.links[self.cur].submit_task(task, prompt, ws) {
            Ok(()) => Ok(()),
            Err(e) => {
                self.skipped.push(e.to_string());
                if self.advance(ws) {
                    Ok(())
                } else {
                    Err(Error::Invalid(format!(
                        "no provider available: {}",
                        self.skipped.join("; ")
                    )))
                }
            }
        }
    }
    fn execute_plan(&mut self, ws: &Workspace, timeout: Duration) -> Result<CmdOut> {
        loop {
            let out = self.links[self.cur].execute_plan(ws, timeout)?;
            match provider_unavailable(&out) {
                Some(why) => {
                    self.skipped.push(format!("{}: {why}", self.name()));
                    if !self.advance(ws) {
                        return Ok(out);
                    }
                }
                None => return Ok(out),
            }
        }
    }
    fn collect_changes(&self, ws: &Workspace) -> Result<Vec<String>> {
        self.links[self.cur].collect_changes(ws)
    }
    fn collect_test_results(
        &self,
        ws: &Workspace,
        gates: &[&Gate],
        timeout: Duration,
    ) -> Vec<GateResult> {
        // Scrub every provider's credentials, not only the active one's.
        let scrub: Vec<String> = self.links.iter().flat_map(|l| l.scrub()).collect();
        gates
            .iter()
            .filter(|g| !g.ci_only)
            .map(|g| GateResult {
                gate: g.id.clone(),
                blocking: g.blocking,
                result: run_cmd(&g.command, &ws.dir, None, timeout, &scrub),
            })
            .collect()
    }
    fn cancel_task(&mut self) -> Result<()> {
        self.prompt = None;
        self.links[self.cur].cancel_task()
    }
    fn report_completion(&self, task: &Task, run: &RunLog) -> String {
        let mut s = run.to_markdown(task, self.name());
        if !self.skipped.is_empty() {
            s.push_str("## Providers skipped\n\n");
            for k in &self.skipped {
                s.push_str(&format!("- {k}\n"))
            }
        }
        s
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Attempt {
    pub number: u32,
    pub provider: String,
    pub agent: CmdOut,
    pub changed_files: Vec<String>,
    pub gates: Vec<GateResult>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RunLog {
    pub task_id: String,
    pub provider: String,
    pub branch: String,
    pub base: String,
    pub start_state: String,
    pub attempts: Vec<Attempt>,
    pub outcome: Status,
    pub committed: bool,
    pub note: String,
}

impl RunLog {
    pub fn to_markdown(&self, task: &Task, provider: &str) -> String {
        let mut s = format!(
            "# OAES run log — {}\n\n- Title: {}\n- Provider: `{provider}`\n- Branch: `{}` (from `{}`)\n- Start: {}\n- Outcome: `{}`\n- Note: {}\n\n",
            task.id,
            task.title,
            self.branch,
            self.base,
            self.start_state,
            self.outcome.label(),
            self.note
        );
        for a in &self.attempts {
            s.push_str(&format!("## Attempt {} (`{}`)\n\nAgent exit: {:?}{} in {:.0}s. Changed files: {}.\n\n| Gate | Blocking | Result | Seconds |\n|---|---|---|---|\n",
                a.number, a.provider, a.agent.code, if a.agent.timed_out { " (timed out)" } else { "" }, a.agent.seconds, a.changed_files.len()));
            for g in &a.gates {
                s.push_str(&format!(
                    "| {} | {} | {} | {:.0} |\n",
                    g.gate,
                    g.blocking,
                    if g.result.ok() { "pass" } else { "FAIL" },
                    g.result.seconds
                ))
            }
            for g in a.gates.iter().filter(|g| !g.result.ok()) {
                s.push_str(&format!("\n<details><summary>{} output (tail)</summary>\n\n```text\n{}\n```\n</details>\n", g.gate, g.result.output_tail))
            }
            s.push('\n');
        }
        s
    }
}

pub fn build_prompt(cfg: &Config, task: &Task, failure: Option<&str>) -> String {
    let read = |p: &str| std::fs::read_to_string(cfg.root.join(p)).unwrap_or_default();
    let mut s = format!("{}\n\n", read("AGENTS.md"));
    if let Some(o) = cfg.agent("orchestrator") {
        s.push_str(&read(&o.instructions));
        s.push_str("\n\n")
    }
    for a in task.agents.iter().filter_map(|a| cfg.agent(a)) {
        s.push_str(&format!(
            "---\n# Role: {}\n{}\n\n",
            a.name,
            read(&a.instructions)
        ))
    }
    s.push_str(&format!("---\n# Task {}\n\nWork only on this task, in the current directory (an isolated worktree on branch `{}`). Do not commit, push, merge, open pull requests or change git configuration; OAES does that after verification.\n\
Write your handoff report to `engineering/HANDOFFS/{}.md` using every heading in `engineering/HANDOFFS/TEMPLATE.md`. Report only commands you actually ran and their real results.\n\nTask specification (JSON):\n```json\n{}\n```\n",
        task.id, task.branch, task.id, serde_json::to_string_pretty(task).unwrap()));
    if let Some(f) = failure {
        s.push_str(&format!("\n# Repair attempt\nThe previous attempt failed these quality gates. Fix the cause; never weaken tests, lints, policies or security checks to make them pass.\n\n```text\n{f}\n```\n"))
    }
    s
}

/// Execute a task end to end. The task must be `Queued`; it ends `AwaitingApproval` (all blocking
/// gates passed, changes committed) or `Blocked` (work so far is still committed to the branch).
pub fn run_task(
    cfg: &Config,
    task: &mut Task,
    adapter: &mut dyn AgentAdapter,
    base: &str,
    today: &str,
) -> Result<RunLog> {
    let s = &cfg.settings;
    let dir = cfg.root.join(&s.worktree_root).join(task.id.to_lowercase());
    if dir.exists() {
        return Err(Error::Invalid(format!(
            "{} already exists: another run holds this task (concurrency lock)",
            dir.display()
        )));
    }
    // Resume: a branch left by an earlier session keeps its commits; nothing is redone.
    let exists = |r: String| git(&cfg.root, &["rev-parse", "--verify", "--quiet", &r]).ok();
    let d = dir.to_string_lossy().to_string();
    let remote = format!("origin/{}", task.branch);
    let (args, resumed): (Vec<&str>, bool) = if exists(format!("refs/heads/{}", task.branch)) {
        (vec!["worktree", "add", &d, &task.branch], true)
    } else if exists(format!("refs/remotes/{remote}")) {
        (
            vec!["worktree", "add", "-b", &task.branch, &d, &remote],
            true,
        )
    } else {
        (vec!["worktree", "add", "-b", &task.branch, &d, base], false)
    };
    let wt = git(&cfg.root, &args);
    if !wt.ok() {
        return Err(Error::Invalid(format!(
            "git worktree add failed: {}",
            wt.output_tail
        )));
    }
    let ws = Workspace {
        dir: dir.clone(),
        branch: task.branch.clone(),
    };
    let start_state = format!(
        "{}{}",
        adapter.inspect_repository(&ws)?,
        if resumed {
            " (resumed from existing task branch)"
        } else {
            ""
        }
    );
    let timeout = Duration::from_secs(s.agent_timeout_minutes * 60);
    let mut log = RunLog {
        task_id: task.id.clone(),
        provider: adapter.name().into(),
        branch: task.branch.clone(),
        base: base.into(),
        start_state,
        attempts: vec![],
        outcome: Status::Blocked,
        committed: false,
        note: String::new(),
    };
    task.transition(
        Status::Executing,
        &format!("agent `{}` started", adapter.name()),
        today,
        s.max_repair_attempts,
    )?;
    let mut failure: Option<String> = None;
    loop {
        let mut prompt = build_prompt(cfg, task, failure.as_deref());
        if resumed && log.attempts.is_empty() {
            prompt.push_str(&format!("\n# Resuming\nBranch `{}` already holds work from an earlier session; the task history above and `engineering/REPORTS/runs/{}.md` say what was done. Continue from the current files. Do not redo completed work.\n", task.branch, task.id));
        }
        if let Err(e) = adapter.submit_task(task, &prompt, &ws) {
            log.note = e.to_string();
            task.transition(Status::Blocked, &log.note, today, s.max_repair_attempts)?;
            break;
        }
        let agent = adapter.execute_plan(&ws, timeout)?;
        let changed = adapter.collect_changes(&ws)?;
        if let Some(why) = provider_unavailable(&agent) {
            log.note = format!("provider `{}` unavailable: {why}", adapter.name());
            log.attempts.push(Attempt {
                number: log.attempts.len() as u32 + 1,
                provider: adapter.name().into(),
                agent,
                changed_files: changed,
                gates: vec![],
            });
            task.transition(Status::Blocked, &log.note, today, s.max_repair_attempts)?;
            break;
        }
        task.transition(
            Status::Verifying,
            &format!(
                "attempt {}: agent exit {:?}, {} files changed",
                log.attempts.len() + 1,
                agent.code,
                changed.len()
            ),
            today,
            s.max_repair_attempts,
        )?;
        let gates = required_gates(cfg, &changed);
        let results = if changed.is_empty() || !agent.ok() {
            vec![]
        } else {
            adapter.collect_test_results(&ws, &gates, timeout)
        };
        let failed: Vec<&GateResult> = results
            .iter()
            .filter(|g| g.blocking && !g.result.ok())
            .collect();
        let problem = if !agent.ok() {
            Some(format!(
                "agent did not finish cleanly (exit {:?}, timed out: {})\n{}",
                agent.code, agent.timed_out, agent.output_tail
            ))
        } else if changed.is_empty() {
            Some("agent produced no changes".to_string())
        } else if !failed.is_empty() {
            Some(
                failed
                    .iter()
                    .map(|g| {
                        format!(
                            "[{}] {}\n{}",
                            g.gate,
                            g.result.argv.join(" "),
                            g.result.output_tail
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n"),
            )
        } else {
            None
        };
        log.attempts.push(Attempt {
            number: log.attempts.len() as u32 + 1,
            provider: adapter.name().into(),
            agent,
            changed_files: changed,
            gates: results,
        });
        match problem {
            None => {
                task.transition(
                    Status::AwaitingApproval,
                    "all blocking gates passed; awaiting independent review and human approval",
                    today,
                    s.max_repair_attempts,
                )?;
                log.note = "verified".into();
                break;
            }
            Some(p) => match task.transition(
                Status::Executing,
                "repair cycle",
                today,
                s.max_repair_attempts,
            ) {
                Ok(()) => failure = Some(p),
                Err(Error::RepairLimit(n)) => {
                    log.note = format!(
                        "blocked after {n} repair attempts: {}",
                        p.lines().next().unwrap_or("")
                    );
                    task.transition(Status::Blocked, &log.note, today, s.max_repair_attempts)?;
                    break;
                }
                Err(e) => return Err(e),
            },
        }
    }
    adapter.cancel_task()?;
    log.outcome = task.status;
    // Preserve all work on the branch, including blocked attempts, with the run log as evidence.
    let report_dir = ws.dir.join("engineering/REPORTS/runs");
    std::fs::create_dir_all(&report_dir)
        .map_err(|e| Error::Io(report_dir.display().to_string(), e))?;
    let log_path = report_dir.join(format!("{}.md", task.id));
    // Earlier sessions' logs on a resumed branch are kept; this session is appended.
    let earlier = std::fs::read_to_string(&log_path)
        .map(|s| s + "\n---\n\n")
        .unwrap_or_default();
    std::fs::write(&log_path, earlier + &adapter.report_completion(task, &log))
        .map_err(|e| Error::Io(log_path.display().to_string(), e))?;
    let msg = format!(
        "oaes: {} {}{}\n\nTask: {}\nOutcome: {}\n",
        task.id,
        task.title,
        if task.status == Status::Blocked {
            " (blocked, work in progress)"
        } else {
            ""
        },
        task.id,
        task.status.label()
    );
    let add = git(&ws.dir, &["add", "-A"]);
    let commit = git(
        &ws.dir,
        &[
            "-c",
            "user.name=OpenRadio OAES",
            "-c",
            "user.email=oaes@users.noreply.github.com",
            "commit",
            "-q",
            "-m",
            &msg,
        ],
    );
    log.committed = add.ok() && commit.ok();
    Ok(log)
}
