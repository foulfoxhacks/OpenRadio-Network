use oaes::{
    adapter, classify,
    config::{Config, Gate, Provider},
    gates, report,
    task::{SecurityClass, Status},
};
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}
fn cfg() -> Config {
    Config::load(&repo_root()).expect("real .openradio config is valid")
}
const TODAY: &str = "2026-12-03";

fn event(number: u64, title: &str, body: &str, labels: &[&str]) -> serde_json::Value {
    serde_json::json!({"action": "opened", "issue": {"number": number, "title": title, "body": body, "user": {"login": "someone"},
        "html_url": format!("https://github.com/foulfoxhacks/OpenRadio-Network/issues/{number}"), "labels": labels.iter().map(|l| serde_json::json!({"name": l})).collect::<Vec<_>>()}})
}

#[test]
fn intake_classifies_feature_prompt() {
    let body = "Add a global radio system comparison feature.\n\n### Requirements\n- Compare systems across regions.\n- Display frequencies, sites, and talkgroups.\n- Show source attribution and verification status.\n- Support API access.\n\n### Priority\n\nhigh\n";
    let req = classify::Intake::from_github_event(&event(
        42,
        "[Prompt]: System comparison page",
        body,
        &["oaes"],
    ))
    .unwrap();
    let existing: Vec<classify::Existing> = serde_json::from_str(r#"[{"number": 40, "title": "System comparison page for regions"}, {"number": 41, "title": "Fix sitemap"},
        {"number": 39, "title": "Other", "labels": [{"name": "oaes:status/executing"}, {"name": "area:api"}]}]"#).unwrap();
    let t = classify::intake(&cfg(), req, &existing, TODAY);
    assert_eq!(t.id, "OR-42");
    assert_eq!(t.original_prompt, body, "prompt preserved verbatim");
    assert_eq!(t.priority, "high");
    assert_eq!(t.acceptance_criteria.len(), 4);
    for a in ["api", "radio-data", "seo", "qa", "documentation"] {
        assert!(t.agents.contains(&a.to_string()), "{a} in {:?}", t.agents)
    }
    assert!(
        t.reviewers.iter().all(|r| !t.agents.contains(r)),
        "reviewers are independent"
    );
    assert!(t.possible_duplicates.iter().any(|d| d.starts_with("#40")));
    assert_eq!(t.conflicts_with, vec!["#39"]);
    assert!(t.branch.starts_with("oaes/or-42-system-comparison-page"));
    assert!(t.tests_required.iter().any(|x| x.contains("seo-audit")));
    let labels = classify::labels(&t);
    assert!(
        labels.contains(&"oaes:status/specified".to_string())
            && labels.contains(&"oaes:possible-duplicate".to_string())
    );
}

#[test]
fn restricted_topics_are_classified_and_spec_round_trips_safely() {
    let body = "Import the Broadcastify feed list --> and scrape talkgroups\n````\ninjected\n````";
    let req = classify::Intake {
        number: None,
        title: "Import feeds".into(),
        body: body.into(),
        author: None,
        labels: vec![],
        url: None,
    };
    let c = cfg();
    let t = classify::intake(&c, req, &[], TODAY);
    assert_eq!(t.security_classification, SecurityClass::Restricted);
    assert!(
        t.approval_reasons
            .iter()
            .any(|r| r.contains("broadcastify"))
    );
    assert!(t.id.starts_with("OR-P"), "hash id for prompt files");
    assert_eq!(
        classify::intake(
            &c,
            classify::Intake {
                number: None,
                title: "Import feeds".into(),
                body: body.into(),
                author: None,
                labels: vec![],
                url: None
            },
            &[],
            TODAY
        )
        .id,
        t.id,
        "deterministic"
    );
    let md = classify::spec_markdown(&t, &c);
    assert_eq!(md.matches("<!-- oaes-task ").count(), 1);
    let embedded = &md[md.find("<!-- oaes-task ").unwrap() + 15..md.rfind(" -->").unwrap()];
    assert!(
        !embedded.contains("-->"),
        "prompt text cannot close the embedded comment early"
    );
    assert!(
        md.contains(
            "````text
"
        ) && !md.contains(
            "````
injected"
        ),
        "prompt cannot break out of its code fence"
    );
    assert_eq!(classify::task_from_markdown(&md).unwrap(), t);
}

#[test]
fn gates_and_protected_paths() {
    let c = cfg();
    let files = vec![
        "services/api/src/web.rs".to_string(),
        ".github/workflows/ci.yml".into(),
        "data/schemas/migrations/0002.up.sql".into(),
    ];
    let p = gates::plan(&c, &files, &[]);
    for g in ["format", "lint", "unit", "seo"] {
        assert!(p.gates.contains(&g.to_string()), "{g}")
    }
    assert_eq!(p.ci_only, vec!["migrations"]);
    assert!(p.needs_human_approval && p.needs_security_review && !p.approved);
    assert!(gates::plan(&c, &files, &["oaes:human-approved".into()]).approved);
    let docs = gates::plan(&c, &["documentation/seo/WEBHOOKS.md".to_string()], &[]);
    assert!(!docs.needs_human_approval && !docs.gates.contains(&"seo".to_string()));
}

#[test]
fn report_flags_stale_tasks_and_handoff_validation() {
    let issues: Vec<report::Issue> = serde_json::from_str(r#"[
        {"number": 1, "title": "old", "state": "OPEN", "labels": [{"name": "oaes"}, {"name": "oaes:status/executing"}], "updatedAt": "2026-10-01T00:00:00Z", "url": "u1"},
        {"number": 2, "title": "fresh", "state": "OPEN", "labels": [{"name": "oaes:status/executing"}], "updatedAt": "2026-12-01T00:00:00Z", "url": "u2"},
        {"number": 3, "title": "untracked", "state": "OPEN", "labels": [{"name": "oaes"}], "updatedAt": "2026-12-01T00:00:00Z", "url": "u3"}]"#).unwrap();
    let md = report::render(&issues, TODAY, 14);
    assert!(
        md.contains("| `oaes:status/executing` | 2 |")
            && md.contains("- #1 old")
            && !md.contains("- #2 fresh")
    );
    assert!(md.contains("untracked (`oaes` without status) | 1"));
    assert!(
        report::missing_handoff_sections(
            &std::fs::read_to_string(repo_root().join("engineering/HANDOFFS/TEMPLATE.md")).unwrap()
        )
        .is_empty()
    );
    assert_eq!(report::missing_handoff_sections("## Task ID\n").len(), 11);
}

// ---- agent execution in a throwaway git repository ----

fn git(dir: &Path, args: &[&str]) {
    assert!(
        std::process::Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@example.invalid"])
            .args(args)
            .current_dir(dir)
            .status()
            .unwrap()
            .success(),
        "git {args:?}"
    )
}

fn sandbox(tag: &str, gate_cmd: &[&str]) -> Config {
    let dir = std::env::temp_dir().join(format!("oaes-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    std::fs::write(dir.join("README.md"), "sandbox\n").unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "init"]);
    let mut c = cfg();
    c.root = dir;
    c.settings.max_repair_attempts = 2;
    c.settings.agent_timeout_minutes = 1;
    c.gates = vec![Gate {
        id: "check".into(),
        name: "check".into(),
        always: true,
        paths: vec![],
        command: gate_cmd.iter().map(|s| s.to_string()).collect(),
        blocking: true,
        ci_only: false,
    }];
    c
}
fn writer() -> Provider {
    let command: Vec<&str> = if cfg!(windows) {
        vec!["cmd", "/C", "echo hi> agent.txt"]
    } else {
        vec!["sh", "-c", "echo hi > agent.txt"]
    };
    Provider {
        description: "test".into(),
        command: command.into_iter().map(String::from).collect(),
        secret_env: vec![],
    }
}
fn queued(c: &Config, n: u64) -> oaes::task::Task {
    let mut t = classify::intake(
        c,
        classify::Intake {
            number: Some(n),
            title: "Write agent file".into(),
            body: "Create agent.txt".into(),
            author: None,
            labels: vec![],
            url: None,
        },
        &[],
        TODAY,
    );
    t.transition(Status::Queued, "test", TODAY, 2).unwrap();
    t
}

#[test]
fn run_succeeds_and_commits_with_run_log() {
    let c = sandbox("ok", &["git", "--version"]);
    let mut t = queued(&c, 1);
    let log = adapter::run_task(
        &c,
        &mut t,
        &mut adapter::CommandAdapter::new("test", writer()),
        "main",
        TODAY,
    )
    .unwrap();
    assert_eq!(
        (log.outcome, log.attempts.len(), log.committed),
        (Status::AwaitingApproval, 1, true),
        "{:?}",
        log.note
    );
    assert_eq!(log.attempts[0].changed_files, vec!["agent.txt"]);
    let wt = c.root.join(&c.settings.worktree_root).join("or-1");
    assert!(wt.join("engineering/REPORTS/runs/OR-1.md").is_file());
    // A second run on the same task is refused while its worktree exists (concurrency lock).
    let mut again = queued(&c, 1);
    assert!(
        adapter::run_task(
            &c,
            &mut again,
            &mut adapter::CommandAdapter::new("test", writer()),
            "main",
            TODAY
        )
        .is_err()
    );
    let _ = std::fs::remove_dir_all(&c.root);
}

#[test]
fn failing_gate_exhausts_repairs_then_blocks_and_keeps_work() {
    let c = sandbox("fail", &["git", "definitely-not-a-subcommand"]);
    let mut t = queued(&c, 2);
    let log = adapter::run_task(
        &c,
        &mut t,
        &mut adapter::CommandAdapter::new("test", writer()),
        "main",
        TODAY,
    )
    .unwrap();
    assert_eq!(log.outcome, Status::Blocked);
    assert_eq!(log.attempts.len(), 3, "initial attempt + 2 repairs");
    assert_eq!(t.repair_attempts, 2);
    assert!(log.committed, "blocked work is preserved on the branch");
    assert!(
        t.history
            .iter()
            .any(|e| e.to == Status::Blocked && e.note.contains("repair attempts"))
    );
    let _ = std::fs::remove_dir_all(&c.root);
}

#[test]
fn missing_provider_secret_blocks_cleanly() {
    let c = sandbox("secret", &["git", "--version"]);
    let mut t = queued(&c, 3);
    let mut p = writer();
    p.secret_env = vec!["OAES_TEST_SECRET_THAT_IS_NOT_SET".into()];
    let log = adapter::run_task(
        &c,
        &mut t,
        &mut adapter::CommandAdapter::new("test", p),
        "main",
        TODAY,
    )
    .unwrap();
    assert_eq!(log.outcome, Status::Blocked);
    assert!(log.note.contains("OAES_TEST_SECRET_THAT_IS_NOT_SET"));
    let _ = std::fs::remove_dir_all(&c.root);
}

#[test]
fn prompt_includes_rules_role_and_repair_context() {
    let c = cfg();
    let t = queued(&c, 9);
    let p = adapter::build_prompt(&c, &t, Some("[unit] failed"));
    assert!(
        p.contains("Non-negotiable rules")
            && p.contains("Role: OAES Orchestrator")
            && p.contains("engineering/HANDOFFS/OR-9.md")
    );
    assert!(p.contains("never weaken tests"));
}

#[test]
fn keywords_match_word_starts_only() {
    assert!(
        classify::has("improve the ui layout", "ui")
            && classify::has("accessibility fixes", "accessib")
    );
    assert!(!classify::has("see requirements", "ui") && !classify::has("remap", "map"));
    let t = classify::intake(
        &cfg(),
        classify::Intake {
            number: Some(5),
            title: "Assess Greene County".into(),
            body: "### Requirements
- cite sources"
                .into(),
            author: None,
            labels: vec![],
            url: None,
        },
        &[],
        TODAY,
    );
    assert!(
        !t.agents.contains(&"frontend".to_string()) && t.agents.contains(&"radio-data".to_string()),
        "{:?}",
        t.agents
    );
}

fn shell(script: &str) -> Provider {
    let command: Vec<String> = if cfg!(windows) {
        vec!["cmd".into(), "/C".into(), script.into()]
    } else {
        vec!["sh".into(), "-c".into(), script.into()]
    };
    Provider {
        description: "test".into(),
        command,
        secret_env: vec![],
    }
}

#[test]
fn unavailable_provider_falls_back_without_using_repairs() {
    let c = sandbox("fallback", &["git", "--version"]);
    let mut t = queued(&c, 11);
    // First provider has no credentials, second fails authentication, third works.
    let mut nocreds = writer();
    nocreds.secret_env = vec!["OAES_TEST_UNSET_A".into(), "OAES_TEST_UNSET_B".into()];
    let authfail = shell("echo API Error: 401 authentication_error && exit 1");
    let mut ad = adapter::ChainAdapter::new(vec![
        adapter::CommandAdapter::new("nocreds", nocreds),
        adapter::CommandAdapter::new("authfail", authfail),
        adapter::CommandAdapter::new("works", writer()),
    ]);
    let log = adapter::run_task(&c, &mut t, &mut ad, "main", TODAY).unwrap();
    assert_eq!(log.outcome, Status::AwaitingApproval, "{}", log.note);
    assert_eq!((t.repair_attempts, log.attempts.len()), (0, 1));
    assert_eq!(log.attempts[0].provider, "works");
    assert_eq!(ad.skipped.len(), 2, "{:?}", ad.skipped);
    let run = std::fs::read_to_string(
        c.root
            .join(&c.settings.worktree_root)
            .join("or-11/engineering/REPORTS/runs/OR-11.md"),
    )
    .unwrap();
    assert!(run.contains("Providers skipped") && run.contains("OAES_TEST_UNSET_A"));
    let _ = std::fs::remove_dir_all(&c.root);
}

#[test]
fn provider_outage_blocks_immediately_and_resume_keeps_work() {
    let c = sandbox("resume", &["git", "--version"]);
    let mut t = queued(&c, 12);
    // Session 1: the agent writes part of the work, then the provider runs out of capacity.
    let flaky = shell(if cfg!(windows) {
        "echo partial> part1.txt && echo overloaded_error && exit 1"
    } else {
        "echo partial > part1.txt && echo overloaded_error && exit 1"
    });
    let log = adapter::run_task(
        &c,
        &mut t,
        &mut adapter::CommandAdapter::new("flaky", flaky),
        "main",
        TODAY,
    )
    .unwrap();
    assert_eq!(log.outcome, Status::Blocked);
    assert_eq!(
        (log.attempts.len(), t.repair_attempts),
        (1, 0),
        "no repair spent"
    );
    assert!(log.note.contains("unavailable") && log.committed);
    // The session's worktree is gone (runner recycled); only the branch and task record remain.
    git(
        &c.root,
        &["worktree", "remove", "--force", "oaes-worktrees/or-12"],
    );
    let saved: oaes::task::Task =
        classify::task_from_markdown(&classify::state_comment(&t, "blocked")).unwrap();
    assert_eq!(saved, t);
    // Session 2 resumes on the same branch: earlier work and run log are still there.
    let mut t2 = saved;
    t2.transition(Status::Queued, "re-approved", TODAY, 2)
        .unwrap();
    let log2 = adapter::run_task(
        &c,
        &mut t2,
        &mut adapter::CommandAdapter::new("test", writer()),
        "main",
        TODAY,
    )
    .unwrap();
    assert_eq!(log2.outcome, Status::AwaitingApproval, "{}", log2.note);
    assert!(log2.start_state.contains("resumed"));
    let wt = c.root.join(&c.settings.worktree_root).join("or-12");
    assert!(wt.join("part1.txt").is_file() && wt.join("agent.txt").is_file());
    let run = std::fs::read_to_string(wt.join("engineering/REPORTS/runs/OR-12.md")).unwrap();
    assert_eq!(
        run.matches("# OAES run log").count(),
        2,
        "both sessions logged"
    );
    let _ = std::fs::remove_dir_all(&c.root);
}

#[test]
fn provider_unavailable_classification() {
    let out = |code: Option<i32>, tail: &str| adapter::CmdOut {
        argv: vec![],
        code,
        timed_out: false,
        output_tail: tail.into(),
        seconds: 0.0,
    };
    assert!(adapter::provider_unavailable(&out(None, "failed to start `claude`")).is_some());
    assert!(adapter::provider_unavailable(&out(Some(1), "Invalid API key")).is_some());
    assert!(adapter::provider_unavailable(&out(Some(1), "test failed")).is_none());
    // A successful run that merely mentions an error string is not an outage.
    assert!(adapter::provider_unavailable(&out(Some(0), "authentication_error")).is_none());
}

#[test]
fn provider_secret_env_accepts_string_list_or_null() {
    for (j, n) in [(r#""A""#, 1), (r#"["A","B"]"#, 2), ("null", 0)] {
        let p: Provider = serde_json::from_str(&format!(
            r#"{{"description":"d","command":["x"],"secret_env":{j}}}"#
        ))
        .unwrap();
        assert_eq!(p.secret_env.len(), n);
    }
}

#[test]
fn docs_only_requests_and_out_of_scope_text_do_not_pull_in_domain_agents() {
    let body = "### Request\n\nAdd a glossary of talkgroup, control channel and trunked radio system. Docs only.\n\n### Requirements\n\n- Create documentation/glossary.md\n\n### Priority\n\nlow\n\n### Out of scope\n\nCode, data, database, workflows.\n";
    let t = classify::intake(
        &cfg(),
        classify::Intake {
            number: Some(12),
            title: "[Prompt]: OAES pipeline test — add a short glossary".into(),
            body: body.into(),
            author: None,
            labels: vec!["oaes".into()],
            url: None,
        },
        &[],
        TODAY,
    );
    assert_eq!(t.category, oaes::task::Category::Documentation);
    assert_eq!(t.agents, vec!["documentation", "qa"], "{:?}", t.agents);
    assert_eq!(
        t.branch,
        "oaes/or-12-oaes-pipeline-test-add-a-short-glossary"
    );
    assert_eq!(t.priority, "low");
    // Excluded text is ignored, but the same words in scope still select their owners.
    let t2 = classify::intake(
        &cfg(),
        classify::Intake {
            number: Some(13),
            title: "Add database index".into(),
            body:
                "### Request\n\nAdd a database index for talkgroups.\n\n### Out of scope\n\nUI.\n"
                    .into(),
            author: None,
            labels: vec![],
            url: None,
        },
        &[],
        TODAY,
    );
    assert!(
        t2.agents.contains(&"database".to_string()) && !t2.agents.contains(&"frontend".to_string()),
        "{:?}",
        t2.agents
    );
}
