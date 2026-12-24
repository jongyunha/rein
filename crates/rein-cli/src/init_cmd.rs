//! `rein init`: asks, creates the files that are missing and measures the
//! first baseline.

use std::io::{BufRead, IsTerminal, Write};
use std::path::Path;

use clap::{Args, ValueEnum};
use rein_core::codeowners::LOCATIONS;
use rein_core::config::Config;
use rein_core::escapes::{FILES, SourceUpdate, first_baseline, missing_baseline};
use rein_core::git::{Git, RepoPath};
use rein_core::init::{
    Answers, CommandError, Written, config_text, not_ignored, owners_text, reject_blocked,
    reject_taken, results_key, split_command, write_files,
};
use rein_core::outcome::{Finding, Outcome};
use rein_core::policy::{CONFIG, is_policy_file, worktree_policy};
use rein_core::rules;
use rein_core::self_check::check_self;
use rein_core::templates;
use rein_core::verify::VerifyRequest;

use crate::catalog::Catalog;
use crate::cli::{Format, TOOL_ERROR, pinned_version, print_out};
use crate::contract_cmd::finish;
use crate::render::{params, printable, render_error, render_update_rows};

#[derive(Args)]
pub(crate) struct InitArgs {
    #[arg(long, value_name = "COMMAND")]
    test: Option<String>,
    #[arg(long, value_name = "PATH")]
    test_results: Option<String>,
    #[arg(long, value_name = "COMMAND")]
    lint: Option<String>,
    #[arg(long, value_name = "PATTERN", value_delimiter = ',')]
    human: Vec<String>,
    #[arg(long, value_name = "@ACCOUNT")]
    owner: Option<String>,
    #[arg(long, value_name = "REF")]
    base: Option<String>,
    #[arg(long, value_enum, value_name = "SERVER")]
    enforce: Option<ServerArg>,
    #[arg(long, requires = "enforce")]
    no_owner_review: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum ServerArg {
    Github,
}

const WORKFLOW: &str = ".github/workflows/rein.yml";
const RULESET: &str = ".github/rein-ruleset.json";

/// What the options say already. All of it can be used.
#[derive(Default)]
struct Given {
    lang: String,
    test: Option<Vec<String>>,
    results: Option<String>,
    lint: Option<Vec<String>>,
    human: Vec<String>,
    owner: Option<String>,
    /// There is a CODEOWNERS, so nobody has to be named.
    has_owners: bool,
}

fn missing(options: &str) -> Finding {
    Finding::new(&rules::ARG_START, "start-answer-missing").param("options", options)
}

fn command(line: &str, option: &str) -> Result<Vec<String>, Finding> {
    let words = split_command(line).map_err(|error| {
        let refused = |key: &str| Finding::new(&rules::ARG_START, key);
        match error {
            CommandError::Empty => refused("start-command-empty").param("option", option),
            CommandError::UnclosedQuote => refused("start-command-quote").param("command", line),
            CommandError::Shell(c) => refused("start-command-shell")
                .param("char", c.to_string())
                .param("command", line),
        }
    })?;
    is_accepted(Answers {
        lint: Some(words.clone()),
        ..Answers::default()
    })?;
    Ok(words)
}

/// Whether rein.toml can hold these answers.
fn is_accepted(answers: Answers) -> Result<(), Finding> {
    let answers = Answers {
        lang: "en".into(),
        ..answers
    };
    config_text(&answers, true, &pinned_version(), &|_| String::new()).map(|_| ())
}

fn results(git: &Git, path: &str) -> Result<String, Finding> {
    if results_key(path).is_none() {
        return Err(Finding::new(&rules::ARG_START, "start-results").param("path", path));
    }
    is_accepted(Answers {
        test: Some((vec!["x".into()], path.into())),
        ..Answers::default()
    })?;
    reject_taken(git, path)?;
    Ok(path.to_string())
}

fn human<'a>(patterns: impl Iterator<Item = &'a str>) -> Result<Vec<String>, Finding> {
    let patterns = patterns.map(str::trim).filter(|p| !p.is_empty());
    let patterns: Vec<String> = patterns.map(String::from).collect();
    is_accepted(Answers {
        human: patterns.clone(),
        ..Answers::default()
    })?;
    Ok(patterns)
}

fn owner(owner: &str) -> Result<String, Finding> {
    owners_text(owner).map(|_| owner.to_string())
}

impl Given {
    fn new(args: &InitArgs, lang: &str, has_owners: bool) -> Result<Given, Finding> {
        let given = |line: &Option<String>, option: &str| {
            let line = line.as_deref();
            line.map(|line| command(line, option)).transpose()
        };
        Ok(Given {
            lang: lang.to_string(),
            test: given(&args.test, "--test")?,
            results: args.test_results.clone(),
            lint: given(&args.lint, "--lint")?,
            human: human(args.human.iter().map(String::as_str))?,
            owner: args.owner.as_deref().map(owner).transpose()?,
            has_owners,
        })
    }

    /// For agents and scripts: nobody can be asked.
    fn answers(self) -> Result<Answers, Finding> {
        let test = match (self.test, self.results) {
            (Some(test), Some(results)) => Some((test, results)),
            (Some(_), None) => return Err(missing("--test-results")),
            (None, Some(_)) => return Err(missing("--test")),
            (None, None) if self.lint.is_none() => {
                return Err(Finding::new(&rules::ARG_START, "start-answer-none"));
            }
            (None, None) => None,
        };
        Ok(Answers {
            lang: self.lang,
            test,
            lint: self.lint,
            human: self.human,
            owner: self.owner,
        })
    }
}

struct Dialog<'a> {
    input: &'a mut dyn BufRead,
    output: &'a mut dyn Write,
    cat: &'a Catalog,
}

impl Dialog<'_> {
    /// Asks until `read` accepts the line. `option` answers the same question.
    fn ask<T>(
        &mut self,
        key: &str,
        option: &str,
        read: impl Fn(&str) -> Result<T, Finding>,
    ) -> Result<T, Finding> {
        let question = self.cat.render(key, &params(&[]));
        // If the question cannot be shown, the answer does not come either.
        let _ = write!(self.output, "\n{question}\n");
        loop {
            let _ = write!(self.output, "> ").and_then(|()| self.output.flush());
            let mut line = String::new();
            match self.input.read_line(&mut line) {
                Ok(0) | Err(_) => return Err(missing(option)),
                Ok(_) => {}
            }
            match read(line.trim()) {
                Ok(answer) => return Ok(answer),
                Err(finding) => {
                    let _ = write!(self.output, "{}", render_error(&finding, self.cat));
                }
            }
        }
    }
}

/// `None` for an empty line.
fn optional<T>(
    read: impl Fn(&str) -> Result<T, Finding>,
) -> impl Fn(&str) -> Result<Option<T>, Finding> {
    move |line| (!line.is_empty()).then(|| read(line)).transpose()
}

/// Asks for whatever the options do not say.
fn ask(
    git: &Git,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    given: Given,
    cat: &Catalog,
) -> Result<Answers, Finding> {
    let mut dialog = Dialog { input, output, cat };
    let test = match given.test {
        Some(test) => Some(test),
        None => dialog.ask(
            "ask-test",
            "--test",
            optional(|line| command(line, "--test")),
        )?,
    };
    let test = match (test, given.results) {
        (None, _) => None,
        (Some(test), Some(results)) => Some((test, results)),
        (Some(test), None) => {
            let results = dialog.ask("ask-test-results", "--test-results", |path| {
                results(git, path)
            })?;
            Some((test, results))
        }
    };
    let has_tests = test.is_some();
    let lint = match given.lint {
        Some(lint) => Some(lint),
        None => dialog.ask("ask-lint", "--lint", |line| {
            if line.is_empty() && !has_tests {
                return Err(Finding::new(&rules::ARG_START, "start-no-check"));
            }
            optional(|line| command(line, "--lint"))(line)
        })?,
    };
    let human = if given.human.is_empty() {
        dialog.ask("ask-human", "--human", |line| human(line.split(',')))?
    } else {
        given.human
    };
    let owner = match given.owner {
        None if !given.has_owners => dialog.ask("ask-owner", "--owner", optional(owner))?,
        owner => owner,
    };
    Ok(Answers {
        lang: given.lang,
        test,
        lint,
        human,
        owner,
    })
}

enum Baseline {
    Written(Vec<SourceUpdate>),
    Kept,
    /// Nothing is declared that it could hold.
    None,
    Failed,
}

/// Whoever writes about this has told agents what decides.
const VERDICT: &str = "rein verify";

struct Report {
    written: Written,
    baseline: Baseline,
    findings: Vec<Finding>,
    /// Options for files that were there already.
    unused: Vec<&'static str>,
    /// What to call once the baseline can be measured.
    again: String,
    base: Option<String>,
    /// What rein.toml now says of the server; `None` if it was there before.
    server: Option<bool>,
    /// An owner came later than rein.toml, which does not count on one.
    is_owner_late: bool,
    /// rein.toml is merged already, so that a change is judged by it.
    is_adopted: bool,
    /// For `--enforce`: what is left to do on the server.
    ruleset: Option<Ruleset>,
}

struct Ruleset {
    /// It was there already, and is not the one asked for.
    is_other: bool,
    needs_owner_review: bool,
    /// As rein.toml has it now.
    server: bool,
}

impl Report {
    fn exit_code(&self) -> i32 {
        let is_blocked = self.findings.iter().any(|f| f.effect != Outcome::Pass);
        if is_blocked || matches!(self.baseline, Baseline::Failed) {
            TOOL_ERROR
        } else {
            0
        }
    }
}

pub(crate) fn init(
    args: InitArgs,
    request: &dyn Fn(Option<String>) -> VerifyRequest,
    format: Format,
    cat: &Catalog,
) -> i32 {
    let git = match Git::discover(Path::new(".")) {
        Ok(git) => git,
        Err(e) => return finish(Err(render_error(&e.to_finding(), cat))),
    };
    match start(&git, args, request, cat) {
        Err(finding) => finish(Err(render_error(&finding, cat))),
        Ok(report) => {
            print_out(&match format {
                Format::Human => render(&git, &report, cat),
                Format::Json => json(&report),
            });
            report.exit_code()
        }
    }
}

/// An error means that nothing was judged, and that no file is written over.
fn start(
    git: &Git,
    args: InitArgs,
    request: &dyn Fn(Option<String>) -> VerifyRequest,
    cat: &Catalog,
) -> Result<Report, Finding> {
    let is_there = |path: &str| git.root().join(path).symlink_metadata().is_ok();
    let owners = LOCATIONS.into_iter().find(|path| is_there(path));
    let given = Given::new(&args, cat.lang().tag(), owners.is_some())?;
    let mut unused = vec![];
    if owners.is_some() && given.owner.is_some() {
        unused.push("--owner");
    }
    let (text, config, owner) = if is_there(CONFIG) {
        let options = [
            ("--test", given.test.is_some()),
            ("--test-results", given.results.is_some()),
            ("--lint", given.lint.is_some()),
            ("--human", !given.human.is_empty()),
        ];
        let options = options.into_iter().filter(|(_, is_given)| *is_given);
        unused.extend(options.map(|(option, _)| option));
        (String::new(), worktree_policy(git)?.config, given.owner)
    } else {
        if let Some(path) = &given.results {
            results(git, path)?;
        }
        // The questions go to stderr.
        let answers = if std::io::stdin().is_terminal() && std::io::stderr().is_terminal() {
            let (mut input, mut output) = (std::io::stdin().lock(), std::io::stderr().lock());
            ask(git, &mut input, &mut output, given, cat)?
        } else {
            given.answers()?
        };
        // It promises a review as well.
        let has_owner = owners.is_some() || answers.owner.is_some();
        let server = has_owner && !args.no_owner_review;
        let comment = |key: &str| cat.render(key, &params(&[]));
        let text = config_text(&answers, server, &pinned_version(), &comment)?;
        let config = Config::from_toml_str(&text)?;
        (text, config, answers.owner)
    };

    let needs_owner_review = !args.no_owner_review;
    if args.enforce.is_some() && needs_owner_review && owners.is_none() && owner.is_none() {
        // GitHub would take the approval of anybody.
        return Err(Finding::new(&rules::ARG_START, "start-enforce-owner"));
    }

    let lang = cat.lang().tag();
    let mut files = vec![
        (CONFIG, text),
        ("AGENTS.md", templates::agents(lang).to_string()),
        ("TRUST.md", templates::trust(lang).to_string()),
    ];
    if let (None, Some(owner)) = (owners, &owner) {
        files.push(("CODEOWNERS", owners_text(owner)?));
    }
    let mut server_files = vec![];
    if args.enforce.is_some() {
        server_files = vec![
            (WORKFLOW, templates::github_workflow(&pinned_version())),
            (RULESET, templates::github_ruleset(needs_owner_review)),
        ];
        for (path, _) in &server_files {
            reject_blocked(git, path)?;
        }
    }
    let results = config.checks.iter().filter_map(|c| c.results.as_ref());
    let results = results.flat_map(|r| r.paths().map(String::from));
    let results: Vec<String> = results.collect();
    let mut written = write_files(git, &files, &results)?;
    let mut findings = not_ignored(git, &results)?;
    written.kept.extend(owners.map(String::from));

    let has_new_owners = written.created.iter().any(|path| path == "CODEOWNERS");
    let is_new = written.created.iter().any(|path| path == CONFIG);
    let base = args.base.clone();
    // Not before the questions: from here on, Ctrl-C only stops the checks.
    let request = request(args.base);
    let baseline = if FILES.iter().any(|file| is_there(file)) {
        // Whatever makes the policy unreadable is among the findings below.
        let missing = worktree_policy(git).map(|policy| missing_baseline(&policy));
        let missing = missing.unwrap_or_default();
        if missing.is_empty() {
            Baseline::Kept
        } else {
            let finding = Finding::new(&rules::ARG_START, "start-baseline-incomplete");
            findings.push(finding.param("checks", missing.join(", ")));
            Baseline::Failed
        }
    } else {
        // The first run also shows whether the commands work at all.
        let is_committed = is_in(git, "HEAD", CONFIG);
        let has_all = |policy| missing_baseline(&policy).is_empty();
        let is_needed = !is_committed || !worktree_policy(git).is_ok_and(has_all);
        match is_needed.then(|| measure(git, &request, cat)).transpose() {
            Ok(None) => Baseline::None,
            Ok(Some(updates)) if updates.is_empty() => Baseline::None,
            Ok(Some(updates)) => {
                let files = FILES.iter().filter(|file| is_there(file));
                written.created.extend(files.map(|file| file.to_string()));
                Baseline::Written(updates)
            }
            Err(failed) => {
                findings.extend(failed);
                Baseline::Failed
            }
        }
    };
    // After the baseline, which is only measured where nothing has changed.
    let server_files = write_files(git, &server_files, &[])?;
    written.created.extend(server_files.created);
    written.kept.extend(server_files.kept);
    for path in &written.created {
        if git.is_ignored(path).map_err(|e| e.to_finding())? {
            let finding = Finding::new(&rules::ARG_START, "start-file-ignored");
            findings.push(finding.param("path", path));
        }
    }
    let mut enforce = String::new();
    if args.enforce.is_some() {
        enforce += " --enforce github";
    }
    if args.no_owner_review {
        enforce += " --no-owner-review";
    }
    let has_no_base = findings.iter().any(|f| f.rule_id == rules::GIT_NO_BASE.id);
    let again = match &base {
        // The same call would fail in the same way.
        _ if has_no_base => format!("rein init --base <branch>{enforce}"),
        Some(base) => format!("rein init --base {base}{enforce}"),
        None => format!("rein init{enforce}"),
    };
    findings.extend(check_self(git.root(), &request.rein_version, request.ci));
    let compared = match &base {
        Some(base) => Some(base.clone()),
        None => git.default_base().map_err(|e| e.to_finding())?,
    };
    let is_adopted = compared.is_some_and(|base| is_in(git, &base, CONFIG));
    Ok(Report {
        written,
        baseline,
        findings,
        unused,
        again,
        base,
        server: is_new.then_some(config.server),
        is_owner_late: !is_new && !config.server && has_new_owners,
        is_adopted,
        ruleset: args.enforce.map(|_| Ruleset {
            is_other: !has_ruleset(git, needs_owner_review),
            needs_owner_review,
            server: config.server,
        }),
    })
}

fn is_in(git: &Git, commit: &str, path: &str) -> bool {
    matches!(git.read_optional(commit, path), Ok(Some(_)))
}

/// Whether the ruleset that is there says what the one of rein says.
fn has_ruleset(git: &Git, needs_owner_review: bool) -> bool {
    let is = std::fs::read(git.root().join(RULESET)).unwrap_or_default();
    let is = serde_json::from_slice::<serde_json::Value>(&is).ok();
    let wanted = templates::github_ruleset(needs_owner_review);
    is.is_some() && is == serde_json::from_str(&wanted).ok()
}

fn measure(
    git: &Git,
    request: &VerifyRequest,
    cat: &Catalog,
) -> Result<Vec<SourceUpdate>, Vec<Finding>> {
    let head = git.rev_parse("HEAD").map_err(|e| vec![e.to_finding()])?;
    if head.is_none() {
        let finding = Finding::new(&rules::ARG_START, "start-no-commit");
        return Err(vec![finding]);
    }
    eprintln!("{}", cat.render("init-measuring", &params(&[])));
    first_baseline(request)
}

fn json(report: &Report) -> String {
    let Written {
        created,
        kept,
        changed,
    } = &report.written;
    let baseline = match report.baseline {
        Baseline::Written(_) => "written",
        Baseline::Kept => "kept",
        Baseline::None => "none",
        Baseline::Failed => "failed",
    };
    let shown = serde_json::json!({
        "created": created,
        "kept": kept,
        "changed": changed,
        "baseline": baseline,
        "findings": report.findings,
        "unused": report.unused,
        "ruleset": report.ruleset.as_ref().map(|r| if r.is_other { "other" } else { "asked for" }),
    });
    format!("{shown:#}\n")
}

fn render(git: &Git, report: &Report, cat: &Catalog) -> String {
    let line = |key: &str, values: &[(&str, &str)]| cat.render(key, &params(values)) + "\n";
    let does_read = |path: &str, text: &str| {
        let bytes = std::fs::read(git.root().join(path)).unwrap_or_default();
        String::from_utf8_lossy(&bytes).contains(text)
    };
    let mut out = String::new();
    // First, since it is long: what to do next stays in sight.
    if !does_read("AGENTS.md", VERDICT) {
        let rules = templates::agents_rules(cat.lang().tag());
        out += &format!("{}\n{rules}\n", line("init-agents", &[]));
    }
    let Written {
        created,
        kept,
        changed,
    } = &report.written;
    for (key, paths) in [
        ("init-created", created),
        ("init-changed", changed),
        ("init-kept", kept),
    ] {
        if !paths.is_empty() {
            out += &line(key, &[("paths", &paths.join(", "))]);
        }
    }
    if !report.unused.is_empty() {
        out += &line("init-unused", &[("options", &report.unused.join(", "))]);
    }
    if let Baseline::Written(updates) = &report.baseline {
        out += &render_update_rows(updates, cat);
    }
    let findings = report.findings.iter();
    out.extend(findings.map(|finding| render_error(finding, cat)));
    if !does_read("CLAUDE.md", "@AGENTS.md") && !does_read("CLAUDE.md", VERDICT) {
        out += &line("init-claude", &[]);
    }
    match report.server {
        _ if report.ruleset.is_some() => {}
        Some(true) => out += &line("init-server-on", &[]),
        Some(false) => out += &line("init-server-off", &[]),
        None if report.is_owner_late => out += &line("init-owner-late", &[]),
        None => {}
    }
    if matches!(report.baseline, Baseline::Failed) {
        out += &line("init-again", &[("command", &report.again)]);
    } else if report.exit_code() == 0 {
        if let Some(base) = &report.base {
            out += &line("init-base", &[("base", base)]);
        }
        let paths = created.iter().chain(changed).cloned();
        let is_policy = |path: &String| {
            RepoPath::from_git(path.as_bytes()).is_ok_and(|path| is_policy_file(&path))
        };
        let (policy, rest): (Vec<_>, Vec<_>) = paths.partition(is_policy);
        if !report.is_adopted {
            out += &line("init-next", &[]);
        } else {
            for (key, paths) in [("init-next-policy", policy), ("init-next-rest", rest)] {
                if !paths.is_empty() {
                    out += &line(key, &[("paths", &paths.join(", "))]);
                }
            }
        }
        // Last, and only once there is something to merge.
        if let Some(ruleset) = &report.ruleset {
            out += &line(
                "init-enforce",
                &[("workflow", WORKFLOW), ("ruleset", RULESET)],
            );
            let left: &[&str] = match (ruleset.needs_owner_review, ruleset.server) {
                _ if ruleset.is_other => &["init-enforce-other"],
                (true, true) => &["init-enforce-review", "init-enforce-stated"],
                (true, false) => &["init-enforce-review", "init-enforce-state"],
                (false, true) => &["init-enforce-alone", "init-enforce-alone-stated"],
                (false, false) => &["init-enforce-alone", "init-enforce-alone-state"],
            };
            for key in left {
                out += &line(key, &[("ruleset", RULESET)]);
            }
        }
    } else {
        out += &line("init-settle", &[]);
    }
    printable(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lang::Lang;

    fn asked(given: Given, lines: &str) -> (Result<Answers, Finding>, String) {
        let mut output = vec![];
        let cat = Catalog::new(Lang::En);
        let folder = tempfile::tempdir().unwrap();
        let run = std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(folder.path())
            .status();
        assert!(run.unwrap().success());
        let git = Git::discover(folder.path()).unwrap();
        let answers = ask(&git, &mut lines.as_bytes(), &mut output, given, &cat);
        (answers, String::from_utf8(output).unwrap())
    }

    fn words(words: &[&str]) -> Vec<String> {
        words.iter().map(|w| w.to_string()).collect()
    }

    #[test]
    fn questions_are_asked_again_until_answered() {
        let lines = "a | b\na 'b\na {b}\nsh test.sh\r\nout/a.txt\n../a.xml\nout/a.xml\n\n\
                     a/{b,c}\n x.ini , **/y.py,\nme\n@me\n";
        let (answers, shown) = asked(Given::default(), lines);
        let expected = Answers {
            lang: String::new(),
            test: Some((words(&["sh", "test.sh"]), "out/a.xml".into())),
            lint: None,
            human: words(&["x.ini", "**/y.py"]),
            owner: Some("@me".into()),
        };
        assert_eq!(answers.unwrap(), expected);
        assert_eq!(shown.matches("[CORE-").count(), 7, "{shown}");
        // Five questions, and seven answers that rein could not use.
        assert_eq!(shown.matches("\n> ").count(), 12);
    }

    #[test]
    fn options_are_not_asked_for() {
        let given = |has_owners| Given {
            test: Some(words(&["t"])),
            results: Some("a.xml".into()),
            human: words(&["x"]),
            has_owners,
            ..Given::default()
        };
        let (answers, shown) = asked(given(true), "\n");
        assert_eq!(answers.unwrap().owner, None);
        assert_eq!(shown.matches("> ").count(), 1, "{shown}");
        let (answers, _) = asked(given(false), "l --all\n@me\n");
        let answers = answers.unwrap();
        assert_eq!(answers.lint, Some(words(&["l", "--all"])));
        assert_eq!(answers.owner.as_deref(), Some("@me"));
    }

    #[test]
    fn one_check_is_needed() {
        let (answers, shown) = asked(Given::default(), "\n\nl\n\n\n");
        let answers = answers.unwrap();
        assert_eq!((answers.test, answers.lint), (None, Some(words(&["l"]))));
        assert_eq!(shown.matches("[CORE-ARG-004]").count(), 1, "{shown}");
    }

    #[test]
    fn the_end_of_the_input_is_no_answer() {
        for (lines, option) in [
            ("", "--test"),
            ("t\n", "--test-results"),
            ("t\na.xml\n", "--lint"),
        ] {
            let error = asked(Given::default(), lines).0.unwrap_err();
            assert_eq!(error.message_key, "start-answer-missing");
            assert_eq!(error.params["options"], option);
        }
    }
}
