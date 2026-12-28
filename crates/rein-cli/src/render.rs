//! Summary → text for people. ASCII symbols only; wording comes from the
//! catalog.

use std::collections::BTreeMap;
use std::fmt::Write;

use rein_core::baseline::BASELINE_FILE;
use rein_core::contract::ContractKind;
use rein_core::criteria::CriterionStatus;
use rein_core::escapes::{EscapesReport, SourceUpdate, Update};
use rein_core::link::LinkMethod;
use rein_core::markers::MarkersReport;
use rein_core::outcome::{Detail, Finding, Outcome};
use rein_core::ratchet::{Escape, EscapeState, MARKERS, today, waiver_finding};
use rein_core::runner::{CheckRun, CheckStatus};
use rein_core::snapshot::Mode;
use rein_core::status::StatusReport;
use rein_core::summary::{ContractRef, Summary, VerifyProfile};
use rein_core::text::{is_hidden, shown_version};

use crate::catalog::{Catalog, catalog_variables};

/// Parameters that are lists or tool output; every other one is one line.
const MULTI_LINE: [&str; 6] = ["paths", "text", "stderr", "tests", "escapes", "covers"];

pub(crate) fn params(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| (k.to_string(), one_line(v)))
        .collect()
}

/// Names come from the code being judged: a line break in one must not be
/// able to start a line of its own, such as a second verdict.
fn one_line(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

pub fn render_human(summary: &Summary, cat: &Catalog) -> String {
    let mut out = header(summary, cat) + "\n";
    let statuses: Vec<String> = summary
        .checks
        .iter()
        .map(|c| cat.render(status_key(c.status), &params(&[])))
        .collect();
    let status_width = statuses.iter().map(|s| width(s)).max().unwrap_or(0);
    let id_width = summary.checks.iter().map(|c| width(&c.id)).max();
    for (check, status) in summary.checks.iter().zip(&statuses) {
        let status = pad(status, status_width);
        let id = pad(&one_line(&check.id), id_width.unwrap_or(0));
        let row = format!("  {status}  {id}  {}", check_detail(check, cat));
        out.push_str(row.trim_end());
        out.push('\n');
        if let (true, Some(log)) = (check.outcome != Outcome::Pass, &check.stdout_log) {
            // The folder holds stdout.log, stderr.log and the results.
            let folder = log.rsplit_once('/').map_or(log.as_str(), |(dir, _)| dir);
            let _ = writeln!(out, "  {}  -> {}", pad("", status_width), one_line(folder));
        }
    }
    out.push_str(&render_contracts(summary, cat));
    for finding in &summary.findings {
        out.push_str(&render_with_places(finding, &summary.escapes, cat));
    }
    let verdict = if summary.profile == VerifyProfile::Dev && summary.exit_code == 0 {
        "verdict-dev".to_string()
    } else {
        format!("verdict-{}", summary.exit_code)
    };
    let verdict = cat.render(&verdict, &params(&[]));
    let _ = writeln!(out, "verdict: {} {verdict}", summary.exit_code);
    printable(out)
}

/// Text from tools must not be able to drive the terminal.
pub(crate) fn printable(mut text: String) -> String {
    text.retain(|c| c == '\n' || !is_hidden(c));
    text
}

/// A finding that ends a command other than `verify`.
pub(crate) fn render_error(finding: &Finding, cat: &Catalog) -> String {
    printable(render_finding(finding, cat))
}

/// One rule per line. Titles come last: they are as long as they like.
pub(crate) fn render_rules(rows: &[[String; 3]]) -> String {
    let widest = |at: usize| rows.iter().map(|r| width(&r[at])).max().unwrap_or(0);
    let widths = [widest(0), widest(1)];
    let line = |[id, effect, title]: &[String; 3]| {
        let (id, effect) = (pad(id, widths[0]), pad(effect, widths[1]));
        format!("{id}  {effect}  {}\n", one_line(title))
    };
    printable(rows.iter().map(line).collect())
}

/// One rule: its ID and title, then each of `lines`.
pub(crate) fn render_rule(id: &str, title: &str, lines: &[String]) -> String {
    let lines = lines.iter().map(|line| format!("  {}\n", one_line(line)));
    printable(format!(
        "{id}  {}\n{}",
        one_line(title),
        lines.collect::<String>()
    ))
}

pub(crate) fn render_status(report: &StatusReport, cat: &Catalog) -> String {
    let mut out = String::new();
    let none = params(&[]);
    for contract in &report.contracts {
        out.push_str(&contract_line(contract, cat));
        let of_contract = report.criteria.iter().filter(|c| c.contract == contract.id);
        let rows: Vec<[String; 3]> = of_contract
            .map(|c| {
                let status = c.status.map_or("criterion-unknown", criterion_key);
                [
                    cat.render(status, &none),
                    one_line(&c.criterion),
                    one_line(&c.text),
                ]
            })
            .collect();
        out.push_str(&table(&rows));
    }
    if report.contracts.is_empty() {
        out.push_str(&(cat.render("contract-status-none", &none) + "\n"));
    }
    for finding in &report.findings {
        out.push_str(&render_finding(finding, cat));
    }
    if let Some(evidence) = &report.evidence {
        let values = params(&[
            ("run_id", &evidence.run_id),
            ("profile", evidence.profile.name()),
        ]);
        out.push_str(&(cat.render("contract-status-evidence", &values) + "\n"));
    } else if report.criteria.iter().any(|c| c.status.is_none()) {
        out.push_str(&(cat.render("contract-status-no-evidence", &none) + "\n"));
    }
    printable(out)
}

pub(crate) fn render_escapes(report: &EscapesReport, cat: &Catalog) -> String {
    let mut out = String::new();
    let none = params(&[]);
    let rows: Vec<[String; 3]> = report
        .escapes
        .iter()
        .map(|e| {
            let state = match e.state {
                EscapeState::Accepted => "escape-accepted",
                EscapeState::Waived => "escape-waived",
                EscapeState::New => "escape-new",
            };
            let source = one_line(e.check_id.as_deref().unwrap_or(MARKERS));
            [cat.render(state, &none), source, one_line(&e.id)]
        })
        .collect();
    for (row, escape) in table(&rows).lines().zip(&report.escapes) {
        let _ = writeln!(out, "{row}");
        if let Some(place) = place(escape) {
            let _ = writeln!(out, "        {place}");
        }
    }
    if !report.unmeasured.is_empty() {
        let checks = params(&[("checks", &report.unmeasured.join(", "))]);
        out.push_str(&(cat.render("escapes-unmeasured", &checks) + "\n"));
    } else if rows.is_empty() && report.evidence.is_some() {
        out.push_str(&(cat.render("escapes-none", &none) + "\n"));
    }
    let today = today();
    for waiver in &report.waivers {
        out.push_str(&render_finding(&waiver_finding(waiver, today), cat));
    }
    for finding in &report.notes {
        out.push_str(&render_with_places(finding, &report.escapes, cat));
    }
    out.push_str(&match &report.evidence {
        Some(evidence) => {
            let values = params(&[
                ("run_id", &evidence.run_id),
                ("profile", evidence.profile.name()),
            ]);
            cat.render("escapes-evidence", &values)
        }
        None if report.last_run_failed => cat.render("escapes-run-failed", &none),
        None => cat.render("contract-status-no-evidence", &none),
    });
    out.push('\n');
    printable(out)
}

/// Such as `a/b.x:3: the line`, or only the first part.
fn place(escape: &Escape) -> Option<String> {
    let location = escape.location.as_ref()?;
    let place = format!("{}:{}", location.path, location.line?);
    let text = escape.text.as_deref();
    Some(one_line(&match text {
        Some(text) => format!("{place}: {text}"),
        None => place,
    }))
}

/// More than these say nothing new about a pattern; JSON has them all.
const MAX_MATCHES: usize = 20;

pub(crate) fn render_markers(report: Option<&MarkersReport>, cat: &Catalog) -> String {
    let Some(report) = report else {
        return cat.render("markers-undeclared", &params(&[])) + "\n";
    };
    let mut out = String::new();
    let mut current = None;
    for found in &report.patterns {
        if let Some(group) = found.group.filter(|g| Some(*g) != current) {
            let values = params(&[("number", &group.to_string())]);
            out.push_str(&(cat.render("markers-group", &values) + "\n"));
            current = Some(group);
        }
        let count = found.lines.len();
        let values = params(&[
            ("kind", found.kind),
            ("pattern", &found.pattern),
            ("count", &count.to_string()),
        ]);
        out.push_str(&(cat.render("markers-pattern", &values) + "\n"));
        for m in found.lines.iter().take(MAX_MATCHES) {
            let line = format!("{}:{}: {}", m.path, m.line, m.text);
            let _ = writeln!(out, "    {}", one_line(&line));
        }
        if count > MAX_MATCHES {
            let _ = writeln!(out, "    ... (+{})", count - MAX_MATCHES);
        }
    }
    let files = params(&[("count", &report.files.to_string())]);
    out.push_str(&(cat.render("markers-searched", &files) + "\n"));
    printable(out)
}

pub(crate) fn render_updates(update: &Update, cat: &Catalog) -> String {
    let mut files: Vec<&str> = update.sources.iter().map(|u| u.file).collect();
    files.dedup();
    let files = params(&[("paths", &files.join(", "))]);
    let next = if update.adopts {
        "baseline-next-yet"
    } else {
        "baseline-next"
    };
    render_update_rows(&update.sources, cat) + &printable(cat.render(next, &files) + "\n")
}

pub(crate) fn render_update_rows(updates: &[SourceUpdate], cat: &Catalog) -> String {
    let mut out = String::new();
    for update in updates {
        let values = params(&[
            ("source", &update.source),
            ("added", &update.added.to_string()),
            ("dropped", &update.dropped.len().to_string()),
        ]);
        let (key, refused) = if update.file == BASELINE_FILE {
            ("baseline-updated", "baseline-refused")
        } else {
            ("baseline-updated-escapes", "baseline-refused-escapes")
        };
        out.push_str(&(cat.render(key, &values) + "\n"));
        for test in &update.dropped {
            let _ = writeln!(out, "    - {}", one_line(test));
        }
        if !update.refused.is_empty() {
            let count = params(&[("count", &update.refused.len().to_string())]);
            out.push_str(&(cat.render(refused, &count) + "\n"));
            for test in &update.refused {
                let _ = writeln!(out, "    {}", one_line(test));
            }
        }
    }
    printable(out)
}

fn render_contracts(summary: &Summary, cat: &Catalog) -> String {
    let mut out = String::new();
    for contract in &summary.contracts {
        out.push_str(&contract_line(contract, cat));
        let of_contract = summary
            .criteria
            .iter()
            .filter(|c| c.contract == contract.id);
        let rows: Vec<[String; 3]> = of_contract
            .map(|c| {
                let count = params(&[("count", &c.tests.len().to_string())]);
                let tests = match c.tests.len() {
                    0 => String::new(),
                    _ => cat.render("tests-count", &count),
                };
                let status = cat.render(criterion_key(c.status), &params(&[]));
                [status, one_line(&c.criterion), tests]
            })
            .collect();
        out.push_str(&table(&rows));
    }
    out
}

fn contract_line(contract: &ContractRef, cat: &Catalog) -> String {
    let kind = match contract.kind {
        ContractKind::Feature => "feature",
        ContractKind::Chore => "chore",
    };
    let link = match contract.link {
        LinkMethod::New => "link-new",
        LinkMethod::Trailer => "link-trailer",
        LinkMethod::Flag => "link-flag",
    };
    let link = cat.render(link, &params(&[]));
    format!("contract {}  {kind}  {link}\n", one_line(&contract.id))
}

fn criterion_key(status: CriterionStatus) -> &'static str {
    match status {
        CriterionStatus::Passed => "criterion-passed",
        CriterionStatus::Failed => "criterion-failed",
        CriterionStatus::Open => "criterion-open",
        CriterionStatus::Manual => "criterion-manual",
    }
}

/// Indented rows with aligned columns.
fn table<const N: usize>(rows: &[[String; N]]) -> String {
    let widths: [usize; N] =
        std::array::from_fn(|i| rows.iter().map(|r| width(&r[i])).max().unwrap_or(0));
    let mut out = String::new();
    for row in rows {
        let cells = row.iter().zip(widths).map(|(cell, to)| pad(cell, to));
        let line = format!("  {}", cells.collect::<Vec<_>>().join("  "));
        out.push_str(line.trim_end());
        out.push('\n');
    }
    out
}

fn header(s: &Summary, cat: &Catalog) -> String {
    let or_dash = |v: &Option<String>| v.clone().unwrap_or_else(|| "-".into());
    let merge_base: String = or_dash(&s.merge_base_sha).chars().take(7).collect();
    let mode = match s.mode {
        Mode::Worktree => "worktree",
        Mode::Commit => "commit",
    };
    let values = params(&[
        ("profile", s.profile.name()),
        ("run_id", &or_dash(&s.run_id)),
        ("mode", mode),
        ("base", &or_dash(&s.base_ref)),
        ("merge_base", &merge_base),
        ("version", &shown_version(&s.rein_version)),
    ]);
    cat.render("header-run", &values)
}

fn status_key(status: CheckStatus) -> &'static str {
    match status {
        CheckStatus::Pass => "status-pass",
        CheckStatus::Fail => "status-fail",
        CheckStatus::Error => "status-error",
        CheckStatus::Skipped => "status-skipped",
        CheckStatus::Timeout => "status-timeout",
    }
}

fn check_detail(check: &CheckRun, cat: &Catalog) -> String {
    if let Some(reason) = &check.skip_reason {
        return cat.render(reason, &params(&[]));
    }
    let seconds = format!("{:.1}s", check.duration_ms as f64 / 1000.0);
    if check.test_count == 0 {
        return format!("{seconds:>7}");
    }
    let count = params(&[("count", &check.test_count.to_string())]);
    format!("{seconds:>7}  ({})", cat.render("tests-count", &count))
}

fn shown(params: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let shown = params.iter().map(|(name, value)| {
        let value = if MULTI_LINE.contains(&name.as_str()) {
            value.trim_end().to_string()
        } else {
            one_line(value)
        };
        (name.clone(), value)
    });
    shown.collect()
}

pub(crate) fn render_detail(detail: &Detail, cat: &Catalog) -> String {
    let mut values = shown(&detail.params);
    let inner = detail.detail.as_ref().map(|d| render_detail(d, cat));
    values.extend(inner.map(|text| ("detail".to_string(), text)));
    cat.render(&detail.message_key, &values)
}

/// With the place of each escape below its ID, which stays alone on its
/// line, to be copied into a waiver.
fn render_with_places(finding: &Finding, escapes: &[Escape], cat: &Catalog) -> String {
    let mut finding = finding.clone();
    if let Some(ids) = finding.params.get_mut("escapes") {
        let with_place = |id: &str| {
            let mut escapes = escapes.iter();
            let found = escapes.find(|e| e.id == id && e.check_id == finding.check_id);
            match found.and_then(place) {
                Some(place) => format!("{id}\n    {place}"),
                None => id.to_string(),
            }
        };
        *ids = ids.lines().map(with_place).collect::<Vec<_>>().join("\n");
    }
    render_finding(&finding, cat)
}

fn render_finding(finding: &Finding, cat: &Catalog) -> String {
    let mut values = shown(&finding.params);
    let detail = finding.detail.as_ref().map(|d| render_detail(d, cat));
    let has_place = catalog_variables(cat.lang(), &finding.message_key).contains("detail");
    let below = detail.clone().filter(|_| !has_place);
    values.extend(detail.map(|text| ("detail".to_string(), text)));
    // Only the message itself starts at the margin.
    let message = cat.render(&finding.message_key, &values);
    let message = message.replace('\n', "\n    ");
    let mut out = format!("[{}] {message}", one_line(&finding.rule_id));
    if let Some(location) = &finding.location {
        let _ = write!(out, "  {}", one_line(&location.path));
        if let Some(line) = location.line {
            let _ = write!(out, ":{line}");
        }
    }
    out.push('\n');
    if let Some(detail) = below {
        let _ = writeln!(out, "    {}", detail.replace('\n', "\n    "));
    }
    let raw = finding.raw_message.as_deref().unwrap_or("");
    if let Some(line) = raw.lines().map(str::trim).find(|l| !l.is_empty()) {
        let _ = writeln!(out, "    {line}");
    }
    for end in &finding.output {
        let _ = writeln!(out, "    {}", one_line(&end.log));
        if end.skipped_lines > 0 {
            let _ = writeln!(out, "        ... (+{})", end.skipped_lines);
        }
        for line in end.text.lines() {
            let _ = writeln!(out, "{}", format!("        {line}").trim_end());
        }
    }
    out
}

/// Terminal columns: Hangul and other non-ASCII letters take two.
fn width(s: &str) -> usize {
    s.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}

fn pad(s: &str, to: usize) -> String {
    format!("{s}{}", " ".repeat(to.saturating_sub(width(s))))
}
