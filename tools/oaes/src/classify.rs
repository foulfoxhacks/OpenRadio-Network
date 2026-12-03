//! Prompt intake: turns an issue / prompt into a [`Task`] without an LLM (deterministic, auditable).
use crate::config::Config;
use crate::task::{Category, Event, SecurityClass, Source, Status, Task};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Debug, Clone, Deserialize)]
pub struct Intake {
    pub number: Option<u64>,
    pub title: String,
    pub body: String,
    pub author: Option<String>,
    pub labels: Vec<String>,
    pub url: Option<String>,
}

/// Existing task (open issue) used for duplicate and conflict detection.
#[derive(Debug, Clone, Deserialize)]
pub struct Existing {
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub labels: Vec<Label>,
}
#[derive(Debug, Clone, Deserialize)]
pub struct Label {
    pub name: String,
}

impl Intake {
    /// From a GitHub `issues` event payload.
    pub fn from_github_event(v: &serde_json::Value) -> Option<Self> {
        let i = v.get("issue")?;
        Some(Self {
            number: i["number"].as_u64(),
            title: i["title"].as_str()?.to_string(),
            body: i["body"].as_str().unwrap_or("").to_string(),
            author: i["user"]["login"].as_str().map(String::from),
            labels: i["labels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|l| l["name"].as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            url: i["html_url"].as_str().map(String::from),
        })
    }
}

fn words(s: &str) -> BTreeSet<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2)
        .map(String::from)
        .collect()
}
/// Keyword match at a word start, so `ui` matches "ui" / "UI work" but not "requirements";
/// keywords may be prefixes (`accessib` matches "accessibility").
pub fn has(text: &str, kw: &str) -> bool {
    let kw = kw.to_lowercase();
    text.match_indices(&kw).any(|(i, _)| {
        text[..i]
            .chars()
            .next_back()
            .is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Text of a markdown section (`### Heading` or `Heading:` line) until the next heading/blank-heading.
fn section<'a>(body: &'a str, names: &[&str]) -> Option<Vec<&'a str>> {
    let lines: Vec<&str> = body.lines().collect();
    let start = lines.iter().position(|l| {
        let t = l
            .trim()
            .trim_start_matches('#')
            .trim()
            .trim_end_matches(':')
            .to_lowercase();
        names.iter().any(|n| t == *n)
    })?;
    Some(
        lines[start + 1..]
            .iter()
            .take_while(|l| {
                !l.trim_start().starts_with('#')
                    && !(l.trim().ends_with(':') && !l.trim_start().starts_with(['-', '*']))
            })
            .copied()
            .collect(),
    )
}
/// `body` without the named sections: what a request excludes must not select agents.
fn without_sections(body: &str, names: &[&str]) -> String {
    let is_heading = |l: &str| {
        let t = l.trim();
        t.starts_with('#') || (t.ends_with(':') && !t.starts_with(['-', '*']))
    };
    let name_of = |l: &str| {
        l.trim()
            .trim_start_matches('#')
            .trim()
            .trim_end_matches(':')
            .to_lowercase()
    };
    let mut skip = false;
    let mut out = String::new();
    for l in body.lines() {
        if is_heading(l) {
            skip = names.iter().any(|n| name_of(l) == *n);
        }
        if !skip {
            out.push_str(l);
            out.push('\n');
        }
    }
    out
}

/// Title without a leading template tag such as `[Prompt]:`.
pub fn bare_title(title: &str) -> &str {
    let t = title.trim();
    match t.strip_prefix('[').and_then(|r| r.split_once(']')) {
        Some((_, r)) => r.trim_start_matches(':').trim(),
        None => t,
    }
}

fn bullets(lines: &[&str]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| {
            let t = l.trim();
            t.strip_prefix("- [ ]")
                .or_else(|| t.strip_prefix("- [x]"))
                .or_else(|| t.strip_prefix("- "))
                .or_else(|| t.strip_prefix("* "))
                .map(|x| x.trim().to_string())
        })
        .filter(|x| !x.is_empty())
        .collect()
}

pub fn slug(s: &str) -> String {
    let mut out = String::new();
    for c in s.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c)
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-')
        }
        if out.len() >= 40 {
            break;
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Deterministic ID: issue-based when available, else a stable FNV-1a hash of the prompt.
pub fn task_id(prefix: &str, number: Option<u64>, title: &str, body: &str) -> String {
    match number {
        Some(n) => format!("{prefix}-{n}"),
        None => {
            let h = format!("{title}\n{body}")
                .bytes()
                .fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
                    (h ^ b as u64).wrapping_mul(0x0100_0000_01b3)
                });
            format!("{prefix}-P{:08x}", h as u32)
        }
    }
}

pub fn intake(cfg: &Config, req: Intake, existing: &[Existing], today: &str) -> Task {
    let text = format!(
        "{}\n{}",
        req.title,
        without_sections(&req.body, &["out of scope", "non-goals"])
    )
    .to_lowercase();
    let docs_only = ["docs only", "documentation only", "docs-only"]
        .iter()
        .any(|k| has(&text, k));
    let labels: Vec<String> = req.labels.iter().map(|l| l.to_lowercase()).collect();
    let lab = |x: &str| labels.iter().any(|l| l == x);
    let title_l = req.title.to_lowercase();
    let category = if lab("security") || title_l.starts_with("[security]") {
        Category::Security
    } else if lab("bug") || title_l.starts_with("[bug]") {
        Category::Bug
    } else if lab("data-correction") || title_l.starts_with("[data]") {
        Category::DataCorrection
    } else if lab("documentation") || title_l.starts_with("[docs]") || docs_only {
        Category::Documentation
    } else if lab("maintenance") || title_l.starts_with("[maintenance]") {
        Category::Maintenance
    } else if lab("enhancement")
        || lab("feature")
        || title_l.starts_with("[feature]")
        || title_l.starts_with("[prompt]")
    {
        Category::Feature
    } else if ["fix ", "crash", "broken", "error", "regression"]
        .iter()
        .any(|k| has(&text, k))
    {
        Category::Bug
    } else {
        Category::Feature
    };
    let priority = section(&req.body, &["priority"])
        .and_then(|l| {
            l.iter()
                .map(|x| x.trim())
                .find(|x| !x.is_empty())
                .map(|x| x.to_lowercase())
        })
        .filter(|p| ["low", "normal", "high", "critical"].contains(&p.as_str()))
        .unwrap_or_else(|| "normal".into());

    // Agents and components from keyword matches.
    let mut agents: BTreeSet<String> = BTreeSet::new();
    // A docs-only request mentions domain terms without asking those owners to change anything.
    for a in cfg.agents.iter().filter(|a| a.implements && !docs_only) {
        if a.keywords.iter().any(|k| has(&text, k)) {
            agents.insert(a.id.clone());
        }
    }
    match category {
        Category::DataCorrection => {
            agents.insert("radio-data".into());
        }
        Category::Documentation => {
            agents.insert("documentation".into());
        }
        Category::Bug => {
            agents.insert("qa".into());
        }
        _ => {}
    }
    if agents.is_empty() {
        agents.insert("backend".into());
    }
    let public_facing = agents
        .iter()
        .any(|a| ["frontend", "seo", "api"].contains(&a.as_str()));
    if public_facing {
        agents.insert("seo".into());
    }
    agents.insert("qa".into());
    agents.insert("documentation".into());
    let components: Vec<String> = agents
        .iter()
        .filter(|a| !["qa", "documentation"].contains(&a.as_str()))
        .cloned()
        .collect();

    // Security classification and approval requirements.
    let restricted: Vec<&String> = cfg
        .permissions
        .restricted_keywords
        .iter()
        .filter(|k| has(&text, k))
        .collect();
    let sensitive: Vec<&String> = cfg
        .permissions
        .sensitive_keywords
        .iter()
        .filter(|k| has(&text, k))
        .collect();
    let security_classification = if category == Category::Security || !restricted.is_empty() {
        SecurityClass::Restricted
    } else if !sensitive.is_empty() {
        SecurityClass::Sensitive
    } else {
        SecurityClass::Standard
    };
    let mut approval_reasons: Vec<String> = restricted
        .iter()
        .map(|k| format!("mentions restricted topic `{k}`"))
        .collect();
    if category == Category::Security {
        approval_reasons.push("security category".into())
    }
    approval_reasons.push("merge always requires human approval (permissions.json: merge)".into());

    // Reviewers: review-capable agents that are not implementing this task.
    let mut reviewers: Vec<String> = Vec::new();
    if security_classification != SecurityClass::Standard
        || agents.contains("backend")
        || agents.contains("api")
    {
        reviewers.push("security".into())
    }
    if public_facing {
        reviewers.push("design-review".into())
    }
    if reviewers.is_empty() {
        reviewers.push("architect".into())
    }
    reviewers.retain(|r| !agents.contains(r));
    if reviewers.is_empty() {
        reviewers.push("security".into())
    }

    let acceptance_criteria = section(&req.body, &["acceptance criteria", "requirements"])
        .map(|l| bullets(&l))
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| {
            vec![
                "The requested behavior is implemented and covered by tests.".into(),
                "Existing functionality and tests keep passing.".into(),
                "Documentation reflects the change.".into(),
            ]
        });
    let mut tests_required = vec![
        "cargo test --workspace".to_string(),
        "cargo clippy --workspace --all-targets -- -D warnings".into(),
    ];
    if public_facing || agents.contains("radio-data") {
        tests_required.push("seo-audit (zero blocking findings)".into())
    }
    if agents.contains("database") {
        tests_required.push("migrations up/down + constraint tests on PostGIS".into())
    }
    if agents.contains("sdrtrunk") {
        tests_required.push("SDRTrunk golden-file and validation tests".into())
    }
    if agents.contains("radio-data") {
        tests_required.push("source policy report".into())
    }

    // Duplicates (title similarity) and conflicts (an executing task on the same area).
    let mine = words(&req.title);
    let mut possible_duplicates = Vec::new();
    let mut conflicts_with = Vec::new();
    for e in existing.iter().filter(|e| Some(e.number) != req.number) {
        let theirs = words(&e.title);
        let inter = mine.intersection(&theirs).count() as f64;
        let union = mine.union(&theirs).count().max(1) as f64;
        if inter / union >= 0.5 {
            possible_duplicates.push(format!("#{} {}", e.number, e.title))
        }
        let executing = e.labels.iter().any(|l| l.name == Status::Executing.label());
        if executing
            && e.labels
                .iter()
                .any(|l| components.iter().any(|c| l.name == format!("area:{c}")))
        {
            conflicts_with.push(format!("#{}", e.number))
        }
    }

    let id = task_id(
        &cfg.settings.task_id_prefix,
        req.number,
        &req.title,
        &req.body,
    );
    let objective = req
        .body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with("<!--"))
        .unwrap_or(&req.title)
        .chars()
        .take(300)
        .collect();
    Task {
        branch: format!(
            "{}{}-{}",
            cfg.settings.branch_prefix,
            id.to_lowercase(),
            slug(bare_title(&req.title))
        ),
        id,
        title: req.title.clone(),
        original_prompt: req.body.clone(),
        source: Source {
            kind: if req.number.is_some() {
                "github_issue".into()
            } else {
                "prompt_file".into()
            },
            reference: req.url.clone().unwrap_or_default(),
            author: req.author.clone(),
        },
        category,
        priority,
        objective,
        components,
        agents: agents.into_iter().collect(),
        reviewers,
        dependencies: vec![],
        acceptance_criteria,
        tests_required,
        security_classification,
        requires_human_approval: true,
        approval_reasons,
        possible_duplicates,
        conflicts_with,
        status: Status::Specified,
        pull_request: None,
        repair_attempts: 0,
        history: vec![
            Event {
                at: today.into(),
                from: None,
                to: Status::Received,
                note: "prompt captured verbatim".into(),
            },
            Event {
                at: today.into(),
                from: Some(Status::Received),
                to: Status::Analyzing,
                note: "deterministic classification".into(),
            },
            Event {
                at: today.into(),
                from: Some(Status::Analyzing),
                to: Status::Specified,
                note: "specification generated".into(),
            },
        ],
    }
}

/// Labels to apply to the issue for this task.
pub fn labels(t: &Task) -> Vec<String> {
    let mut l = vec![
        "oaes".to_string(),
        t.status.label(),
        format!(
            "oaes:class/{}",
            serde_json::to_value(t.security_classification)
                .unwrap()
                .as_str()
                .unwrap()
        ),
    ];
    l.extend(t.components.iter().map(|c| format!("area:{c}")));
    if !t.possible_duplicates.is_empty() {
        l.push("oaes:possible-duplicate".into())
    }
    if !t.conflicts_with.is_empty() {
        l.push("oaes:conflict".into())
    }
    l
}

/// Markdown specification posted on the issue. The machine-readable task is embedded so later
/// workflows recover it exactly; `-->` is escaped so prompt text cannot close the comment.
pub fn spec_markdown(t: &Task, cfg: &Config) -> String {
    let list = |v: &[String]| {
        if v.is_empty() {
            "- none\n".to_string()
        } else {
            v.iter().map(|x| format!("- {x}\n")).collect()
        }
    };
    let names = |v: &[String]| {
        v.iter()
            .map(|a| {
                cfg.agent(a)
                    .map(|x| x.name.clone())
                    .unwrap_or_else(|| a.clone())
            })
            .collect::<Vec<_>>()
            .join(", ")
    };
    let json = serde_json::to_string(t)
        .unwrap()
        .replace("-->", "--\\u003e");
    format!(
        "## OAES engineering specification — {id}\n\n**Objective:** {obj}\n\n| Field | Value |\n|---|---|\n| Category | {cat:?} |\n| Priority | {pri} |\n| Security classification | {sec:?} |\n| Implementing agents | {ag} |\n| Independent reviewers | {rv} |\n| Branch | `{br}` |\n| Status | `{st}` |\n\n\
### Acceptance criteria\n{ac}\n### Required verification\n{tr}\n### Approval requirements\n{ap}\n### Possible duplicates\n{dup}\n### Conflicts with executing tasks\n{cf}\n\
### Out of scope\n- Anything not in the acceptance criteria. Licensing, security-boundary and production changes need explicit human approval.\n\n\
### Next step\nA maintainer applies `{exec}` to start agent execution. Agents never merge; merging needs a human review.\n\n<details><summary>Original prompt (verbatim)</summary>\n\n````text\n{orig}\n````\n</details>\n\n<!-- oaes-task {json} -->\n",
        id = t.id,
        obj = t.objective,
        cat = t.category,
        pri = t.priority,
        sec = t.security_classification,
        ag = names(&t.agents),
        rv = names(&t.reviewers),
        br = t.branch,
        st = t.status.label(),
        ac = list(&t.acceptance_criteria),
        tr = list(&t.tests_required),
        ap = list(&t.approval_reasons),
        dup = list(&t.possible_duplicates),
        cf = list(&t.conflicts_with),
        exec = cfg.settings.execute_label,
        orig = t.original_prompt.replace("````", "` ` ` `")
    )
}

/// Short issue comment carrying the current task record, posted after every run so the next
/// session resumes from it (recovery takes the last embedded record).
pub fn state_comment(t: &Task, note: &str) -> String {
    let json = serde_json::to_string(t)
        .unwrap()
        .replace("-->", "--\\u003e");
    let last = t.history.last().map_or("", |e| e.note.as_str());
    format!(
        "**OAES state:** `{}` on `{}`. Repair attempts used: {}. {note}\n\nLast event: {last}\n\n<!-- oaes-task {json} -->\n",
        t.status.label(),
        t.branch,
        t.repair_attempts
    )
}

/// Recover a task embedded by [`spec_markdown`] or [`state_comment`].
pub fn task_from_markdown(md: &str) -> Option<Task> {
    let start = md.rfind("<!-- oaes-task ")? + "<!-- oaes-task ".len();
    let end = md[start..].find(" -->")? + start;
    serde_json::from_str(&md[start..end]).ok()
}
