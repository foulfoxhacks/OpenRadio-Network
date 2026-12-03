//! `oaes` command line. Run `oaes help` for usage.
use oaes::{
    adapter, classify,
    config::Config,
    gates, report,
    task::{Status, Task},
};
use std::path::PathBuf;

const USAGE: &str = "oaes — OpenRadio Autonomous Engineering System

USAGE: oaes <command> [options]          (all commands accept --root <repo>, default .)

  check                                   validate .openradio config, agents, schemas, handoff template
  intake  --event <github-event.json> | --title <t> --prompt-file <f>
          [--existing <gh-issues.json>] [--out-task f] [--out-comment f] [--out-labels f] [--today YYYY-MM-DD]
  recover --comment <md> --out-task <f>   extract the task JSON embedded in a spec comment
  transition --task <f> --to <state> [--note text] [--today d]
  gates   --files <changed-files.txt> [--labels a,b] [--enforce]
  prompt  --task <f>                      print the prompt an agent would receive
  run     --task <f> [--provider name] [--no-fallback] [--base ref] [--out-task f] [--today d]
          resumes a blocked or interrupted task from its existing branch
  state-comment --task <f> [--note text]  issue comment carrying the task record for the next session
  report  --issues <gh-issues.json> [--today d]
  validate-handoff <report.md>
";

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = real_main(&args) {
        eprintln!("error: {e}");
        std::process::exit(1)
    }
}

fn opt<'a>(a: &'a [String], k: &str) -> Option<&'a str> {
    a.iter()
        .position(|x| x == k)
        .and_then(|i| a.get(i + 1))
        .map(String::as_str)
}
fn need<'a>(a: &'a [String], k: &str) -> Result<&'a str, String> {
    opt(a, k).ok_or_else(|| format!("missing {k}\n\n{USAGE}"))
}
fn read(p: &str) -> Result<String, String> {
    std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}"))
}
fn write(p: Option<&str>, s: &str) -> Result<(), String> {
    match p {
        Some(p) => std::fs::write(p, s).map_err(|e| format!("{p}: {e}")),
        None => {
            println!("{s}");
            Ok(())
        }
    }
}
fn load_task(p: &str) -> Result<Task, String> {
    serde_json::from_str(&read(p)?).map_err(|e| format!("{p}: {e}"))
}

fn real_main(a: &[String]) -> Result<(), String> {
    let root = PathBuf::from(opt(a, "--root").unwrap_or("."));
    let today = opt(a, "--today")
        .map(String::from)
        .unwrap_or_else(today_utc);
    let cfg = || Config::load(&root).map_err(|e| e.to_string());
    match a.first().map(String::as_str) {
        Some("check") => {
            let c = cfg()?;
            for f in [
                ".openradio/task-schema.json",
                ".openradio/prompt-schema.json",
            ] {
                serde_json::from_str::<serde_json::Value>(&read(&root.join(f).to_string_lossy())?)
                    .map_err(|e| format!("{f}: {e}"))?;
            }
            let missing = report::missing_handoff_sections(&read(
                &root
                    .join("engineering/HANDOFFS/TEMPLATE.md")
                    .to_string_lossy(),
            )?);
            if !missing.is_empty() {
                return Err(format!("handoff template missing sections: {missing:?}"));
            }
            // Documentation drift: every path in AGENTS.md's "What exists" table must exist.
            let agents_md = read(&root.join("AGENTS.md").to_string_lossy())?;
            let stale: Vec<&str> = agents_md
                .lines()
                .filter(|l| l.starts_with("| `"))
                .filter_map(|l| l.split('`').nth(1))
                .filter(|p| !root.join(p.trim_end_matches('/')).exists())
                .collect();
            if !stale.is_empty() {
                return Err(format!(
                    "AGENTS.md lists paths that do not exist: {stale:?}"
                ));
            }
            println!(
                "OAES configuration OK: {} agents, {} gates, {} providers, {} protected paths",
                c.agents.len(),
                c.gates.len(),
                c.settings.providers.len(),
                c.permissions.protected_paths.len()
            );
            Ok(())
        }
        Some("intake") => {
            let c = cfg()?;
            let req = match opt(a, "--event") {
                Some(p) => classify::Intake::from_github_event(
                    &serde_json::from_str(&read(p)?).map_err(|e| e.to_string())?,
                )
                .ok_or("event has no issue")?,
                None => classify::Intake {
                    number: None,
                    title: need(a, "--title")?.into(),
                    body: read(need(a, "--prompt-file")?)?,
                    author: None,
                    labels: vec![],
                    url: None,
                },
            };
            let existing: Vec<classify::Existing> = match opt(a, "--existing") {
                Some(p) => serde_json::from_str(&read(p)?).map_err(|e| format!("{p}: {e}"))?,
                None => vec![],
            };
            let t = classify::intake(&c, req, &existing, &today);
            write(opt(a, "--out-comment"), &classify::spec_markdown(&t, &c))?;
            write(opt(a, "--out-labels"), &classify::labels(&t).join("\n"))?;
            write(
                opt(a, "--out-task"),
                &serde_json::to_string_pretty(&t).unwrap(),
            )
        }
        Some("recover") => {
            let t = classify::task_from_markdown(&read(need(a, "--comment")?)?)
                .ok_or("no oaes-task block found")?;
            write(
                opt(a, "--out-task"),
                &serde_json::to_string_pretty(&t).unwrap(),
            )
        }
        Some("transition") => {
            let c = cfg()?;
            let p = need(a, "--task")?;
            let mut t = load_task(p)?;
            let to: Status =
                serde_json::from_value(serde_json::Value::String(need(a, "--to")?.into()))
                    .map_err(|e| e.to_string())?;
            t.transition(
                to,
                opt(a, "--note").unwrap_or(""),
                &today,
                c.settings.max_repair_attempts,
            )
            .map_err(|e| e.to_string())?;
            write(Some(p), &serde_json::to_string_pretty(&t).unwrap())
        }
        Some("gates") => {
            let c = cfg()?;
            let files: Vec<String> = read(need(a, "--files")?)?
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            let labels: Vec<String> = opt(a, "--labels")
                .unwrap_or("")
                .split(',')
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .map(String::from)
                .collect();
            let plan = gates::plan(&c, &files, &labels);
            println!("{}", serde_json::to_string_pretty(&plan).unwrap());
            if a.iter().any(|x| x == "--enforce") && plan.needs_human_approval && !plan.approved {
                eprintln!(
                    "protected paths changed; a maintainer must review and apply `{}`",
                    c.settings.approval_label
                );
                std::process::exit(3);
            }
            Ok(())
        }
        Some("prompt") => {
            let c = cfg()?;
            println!(
                "{}",
                adapter::build_prompt(&c, &load_task(need(a, "--task")?)?, None)
            );
            Ok(())
        }
        Some("run") => {
            let c = cfg()?;
            let p = need(a, "--task")?;
            let mut t = load_task(p)?;
            let max = c.settings.max_repair_attempts;
            let mv = |t: &mut Task, to, note: &str| t.transition(to, note, &today, max);
            match t.status {
                Status::Specified => mv(&mut t, Status::Queued, "approved for execution"),
                // A session that died mid-run left this state behind; its branch keeps the work.
                Status::Executing | Status::Verifying => mv(
                    &mut t,
                    Status::Blocked,
                    "previous session ended before finishing",
                )
                .and_then(|_| mv(&mut t, Status::Queued, "resumed")),
                Status::Blocked => {
                    // Re-approval by a maintainer grants a fresh repair budget.
                    t.repair_attempts = 0;
                    mv(
                        &mut t,
                        Status::Queued,
                        "re-approved; resuming with a fresh repair budget",
                    )
                }
                _ => Ok(()),
            }
            .map_err(|e| e.to_string())?;
            let first = opt(a, "--provider").unwrap_or(&c.settings.default_provider);
            let mut names = vec![first.to_string()];
            if !a.iter().any(|x| x == "--no-fallback") {
                for f in &c.settings.fallback_providers {
                    if !names.contains(f) {
                        names.push(f.clone())
                    }
                }
            }
            let links = names
                .iter()
                .map(|n| {
                    c.settings
                        .providers
                        .get(n)
                        .cloned()
                        .map(|p| adapter::CommandAdapter::new(n, p))
                        .ok_or(format!("unknown provider `{n}`"))
                })
                .collect::<Result<Vec<_>, _>>()?;
            let mut ad = adapter::ChainAdapter::new(links);
            let log = adapter::run_task(
                &c,
                &mut t,
                &mut ad,
                opt(a, "--base").unwrap_or("HEAD"),
                &today,
            )
            .map_err(|e| e.to_string())?;
            write(
                Some(opt(a, "--out-task").unwrap_or(p)),
                &serde_json::to_string_pretty(&t).unwrap(),
            )?;
            println!("{}", serde_json::to_string_pretty(&serde_json::json!({"outcome": log.outcome, "branch": log.branch, "attempts": log.attempts.len(), "committed": log.committed, "note": log.note})).unwrap());
            if log.outcome == Status::Blocked {
                std::process::exit(4)
            }
            Ok(())
        }
        Some("state-comment") => {
            let t = load_task(need(a, "--task")?)?;
            print!(
                "{}",
                classify::state_comment(&t, opt(a, "--note").unwrap_or(""))
            );
            Ok(())
        }
        Some("report") => {
            let c = cfg()?;
            let issues: Vec<report::Issue> =
                serde_json::from_str(&read(need(a, "--issues")?)?).map_err(|e| e.to_string())?;
            println!(
                "{}",
                report::render(&issues, &today, c.settings.stale_after_days)
            );
            Ok(())
        }
        Some("validate-handoff") => {
            let p = a.get(1).ok_or("missing report path")?;
            let missing = report::missing_handoff_sections(&read(p)?);
            if missing.is_empty() {
                println!("{p}: all handoff sections present");
                Ok(())
            } else {
                Err(format!("{p}: missing sections {missing:?}"))
            }
        }
        _ => {
            print!("{USAGE}");
            Ok(())
        }
    }
}

fn today_utc() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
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
