//! `rein init`: from a few answers to the first policy of a repository. It
//! asks for commands and never guesses them, since rein knows no tools.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::Path;

use serde::Serialize;
use toml::Value;

use crate::codeowners::CodeOwners;
use crate::config::Config;
use crate::git::{Git, RepoPath};
use crate::outcome::{Detail, Finding, foreign, why};
use crate::rules;
use crate::text::is_blank;

/// Why a line is not a program and its arguments.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandError {
    Empty,
    UnclosedQuote,
    /// Only a shell gives this character its meaning.
    Shell(char),
}

const SHELL: &str = "|&;<>$`*?()[";

/// Splits at spaces outside of quotes. Nothing else is special: a backslash
/// is part of a Windows path. What a shell would treat in another way is an
/// error, so that no command silently means something else.
pub fn split_command(line: &str) -> Result<Vec<String>, CommandError> {
    let mut words: Vec<String> = vec![];
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    for c in line.chars() {
        match quote {
            Some(open) if c == open => quote = None,
            Some('"') if matches!(c, '$' | '`') => return Err(CommandError::Shell(c)),
            Some(_) => word.get_or_insert_default().push(c),
            None if c.is_whitespace() => words.extend(word.take()),
            None if matches!(c, '"' | '\'') => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            None if SHELL.contains(c) || (matches!(c, '~' | '#') && word.is_none()) => {
                return Err(CommandError::Shell(c));
            }
            None => word.get_or_insert_default().push(c),
        }
    }
    if quote.is_some() {
        return Err(CommandError::UnclosedQuote);
    }
    words.extend(word);
    let program = words.first().filter(|program| !is_blank(program));
    let program = program.ok_or(CommandError::Empty)?;
    // `CI=1 make`: a shell sets a variable, a program of this name is rare.
    let is_name = |name: &str| {
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
    };
    match program.split_once('=') {
        Some((name, _)) if is_name(name) => Err(CommandError::Shell('=')),
        _ => Ok(words),
    }
}

/// The key of `[check.results]` for this file.
pub fn results_key(path: &str) -> Option<&'static str> {
    let path = path.to_ascii_lowercase();
    let formats = [(".xml", "junit"), (".json", "test_results")];
    let format = formats.into_iter().find(|(end, _)| path.ends_with(end));
    format.map(|(_, key)| key)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Answers {
    pub lang: String,
    /// The command, and the file with its results.
    pub test: Option<(Vec<String>, String)>,
    pub lint: Option<Vec<String>>,
    /// Patterns of files that people own, on top of the default ones.
    pub human: Vec<String>,
    /// Who reviews what people own, as CODEOWNERS writes it.
    pub owner: Option<String>,
}

/// An example, and the only tool that rein names.
const SECRETS: &str = "\
#   [[check]]
#   id = \"repo:secrets\"
#   program = \"gitleaks\"
#   args = [\"dir\", \"--report-format\", \"sarif\", \"--report-path\", \"{out_dir}/secrets.sarif\", \".\"]
#   kind = \"lint\"
#   results = { sarif = \"{out_dir}/secrets.sarif\" }
#   sarif = { rule_prefix = \"SECRET\", fail_on = [\"note\"] }
";

pub const TEST_CHECK: &str = "repo:test";

/// `rein.toml`, once it is sure that it can be read. `comment` gives the text
/// for a key of the catalog.
pub fn config_text(
    answers: &Answers,
    server: bool,
    version: &semver::Version,
    comment: &dyn Fn(&str) -> String,
) -> Result<String, Finding> {
    let string = |text: &str| Value::from(text).to_string();
    let list = |texts: &[String]| Value::from(texts.to_vec()).to_string();
    let comment = |key: &str| -> String {
        let text = comment(key);
        text.lines().map(|line| format!("# {line}\n")).collect()
    };
    let check = |id: &str, kind: &str, words: &[String]| {
        format!(
            "\n[[check]]\nid = \"{id}\"\nprogram = {}\nargs = {}\nkind = \"{kind}\"\n",
            string(&words[0]),
            list(&words[1..]),
        )
    };
    let mut text = format!(
        "{}\n{}rein = \"={version}\"\nlang = {}\n\n[ownership]\n{}human = {}\n\n\
         [enforce]\n{}server = {server}\n",
        comment("init-comment-recipes"),
        comment("init-comment-version"),
        string(&answers.lang),
        comment("init-comment-human"),
        list(&answers.human),
        comment("init-comment-server"),
    );
    if let Some((words, results)) = &answers.test {
        let key = results_key(results).unwrap_or("junit");
        text += &check(TEST_CHECK, "test", words);
        text += &format!("results = {{ {key} = {} }}\n", string(results));
        text += &comment("init-comment-exit");
    }
    if let Some(words) = &answers.lint {
        text += &check("repo:lint", "lint", words);
    }
    text += "\n";
    text += &comment("init-comment-secrets");
    text += SECRETS;
    Config::from_toml_str(&text)?;
    Ok(text)
}

/// `CODEOWNERS` with one owner of everything.
pub fn owners_text(owner: &str) -> Result<String, Finding> {
    let text = format!("* {owner}\n");
    let any = RepoPath::from_git(b"rein.toml").expect("a plain name");
    let is_line = !owner.contains(char::is_control);
    let owners = CodeOwners::parse(text.as_bytes()).ok();
    if is_line && owners.is_some_and(|owners| owners.is_owned(&any)) {
        return Ok(text);
    }
    Err(Finding::new(&rules::ARG_START, "start-owner").param("owner", owner))
}

/// Paths relative to the root of the repository.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Written {
    pub created: Vec<String>,
    pub kept: Vec<String>,
    pub changed: Vec<String>,
}

const GITIGNORE: &str = ".gitignore";

fn unwritable(path: &str, detail: Detail) -> Finding {
    Finding::new(&rules::ARG_START, "start-unwritable")
        .param("path", path)
        .because(detail)
}

fn create(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)
}

/// Files that can be there and that git should ignore, each with the line for
/// `.gitignore`: the records of rein, and results at `paths`.
pub(crate) fn to_ignore(paths: &[String]) -> Vec<(String, String)> {
    let mut all = vec![(".rein/out/x".to_string(), "/.rein/out/".to_string())];
    // rein puts away by itself what goes into its own folders.
    for path in paths.iter().filter(|path| !path.starts_with('{')) {
        // git compares names, and no name is `.` or `..`.
        let mut names: Vec<&str> = vec![];
        for name in path.split(|c| c == '/' || std::path::is_separator(c)) {
            match name {
                "" | "." => {}
                ".." => drop(names.pop()),
                name => names.push(name),
            }
        }
        let path = names.join("/");
        // `[` has no meaning in a path of rein.toml, but has one here.
        let line = path.replace('\\', "\\\\").replace('[', "\\[");
        all.push((path.replace('*', "x"), format!("/{line}")));
    }
    all
}

/// What of it git does not ignore, for example because another .gitignore
/// says so.
pub fn not_ignored(git: &Git, paths: &[String]) -> Result<Vec<Finding>, Finding> {
    let mut findings = vec![];
    for (path, _) in to_ignore(paths) {
        if !git.has_ignore_rule(&path).map_err(|e| e.to_finding())? {
            let finding = Finding::new(&rules::ARG_START, "start-not-ignored");
            findings.push(finding.param("path", path));
        }
    }
    Ok(findings)
}

/// Whether `results` can be the results of a check that never ran.
pub fn reject_taken(git: &Git, results: &str) -> Result<(), Finding> {
    crate::runner::reject_taken(git, results)
}

/// What to add to `.gitignore` so that git ignores the records of rein and
/// these files as well.
fn ignored_as_well(git: &Git, paths: &[String]) -> Result<String, Finding> {
    let file = git.root().join(GITIGNORE);
    let before = match file.symlink_metadata() {
        Err(e) if e.kind() == ErrorKind::NotFound => vec![],
        Ok(there) if there.is_file() => {
            std::fs::read(&file).map_err(|e| unwritable(GITIGNORE, foreign(e)))?
        }
        Ok(_) => return Err(unwritable(GITIGNORE, why("why-not-a-file"))),
        Err(e) => return Err(unwritable(GITIGNORE, foreign(e))),
    };
    let mut lines = vec![];
    let text = String::from_utf8_lossy(&before);
    for (path, line) in to_ignore(paths) {
        let is_ignored = git.has_ignore_rule(&path).map_err(|e| e.to_finding())?;
        // A line that did not help will not help a second time.
        if !is_ignored && !lines.contains(&line) && !text.lines().any(|l| l == line) {
            lines.push(line);
        }
    }
    if !lines.is_empty() && file.exists() {
        // Before anything is written: whether it may grow.
        let opened = OpenOptions::new().append(true).open(&file);
        opened.map_err(|e| unwritable(GITIGNORE, foreign(e)))?;
    }
    let end = if before.windows(2).any(|pair| pair == b"\r\n") {
        "\r\n"
    } else {
        "\n"
    };
    let is_open = !lines.is_empty() && !before.is_empty() && !before.ends_with(b"\n");
    let first = if is_open { end } else { "" };
    let lines: String = lines.iter().map(|line| format!("{line}{end}")).collect();
    Ok(format!("{first}{lines}"))
}

/// Whether something other than a folder stands where `path` needs one. A link
/// could lead out of the repository.
pub fn reject_blocked(git: &Git, path: &str) -> Result<(), Finding> {
    for (at, _) in path.match_indices('/') {
        let folder = &path[..at];
        match git.root().join(folder).symlink_metadata() {
            Ok(there) if there.is_dir() => {}
            Ok(_) => {
                return Err(unwritable(
                    path,
                    why("why-not-a-folder").with("path", folder),
                ));
            }
            Err(e) if e.kind() == ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(unwritable(path, foreign(e))),
        }
    }
    Ok(())
}

/// Creates `files` where nothing is in the way, and lets git ignore the
/// records of rein and `ignore`. What exists stays as it is; only
/// `.gitignore` may get more lines.
pub fn write_files(
    git: &Git,
    files: &[(&str, String)],
    ignore: &[String],
) -> Result<Written, Finding> {
    let mut written = Written::default();
    // Before anything is written: this may not work.
    let added = ignored_as_well(git, ignore)?;
    for (path, _) in files {
        reject_blocked(git, path)?;
    }
    for (path, text) in files {
        // Not only a file is in the way: also a folder, and a link to nowhere.
        if git.root().join(path).symlink_metadata().is_ok() {
            written.kept.push(path.to_string());
            continue;
        }
        let file = git.root().join(path);
        let folder = file.parent().expect("a file below the root");
        let made = std::fs::create_dir_all(folder).and_then(|()| create(&file, text.as_bytes()));
        made.map_err(|e| unwritable(path, foreign(e)))?;
        written.created.push(path.to_string());
    }
    if added.is_empty() {
        return Ok(written);
    }
    let path = git.root().join(GITIGNORE);
    if path.symlink_metadata().is_err() {
        create(&path, added.as_bytes()).map_err(|e| unwritable(GITIGNORE, foreign(e)))?;
        written.created.push(GITIGNORE.to_string());
    } else {
        let file = OpenOptions::new().append(true).open(&path);
        let done = file.and_then(|mut file| file.write_all(added.as_bytes()));
        done.map_err(|e| unwritable(GITIGNORE, foreign(e)))?;
        written.changed.push(GITIGNORE.to_string());
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(line: &str) -> Vec<String> {
        split_command(line).unwrap_or_else(|e| panic!("{line}: {e:?}"))
    }

    #[test]
    fn a_command_line_is_split_without_a_shell() {
        for (line, words) in [
            (
                "pytest --junitxml=out/j.xml",
                &["pytest", "--junitxml=out/j.xml"][..],
            ),
            ("  a\t b ", &["a", "b"]),
            (r#"sh -c "a b""#, &["sh", "-c", "a b"]),
            (r#"a --x="b c"'d e'"#, &["a", "--x=b cd e"]),
            (r".\gradlew.bat test", &[r".\gradlew.bat", "test"]),
            (
                r#""C:\Program Files\x.exe" -v"#,
                &[r"C:\Program Files\x.exe", "-v"],
            ),
            ("a ''", &["a", ""]),
            ("a '$x | *'", &["a", "$x | *"]),
            ("a \"b | c * d\"", &["a", "b | c * d"]),
            ("a b~1 c#d --x=y", &["a", "b~1", "c#d", "--x=y"]),
        ] {
            assert_eq!(split(line), words, "{line}");
        }
    }

    #[test]
    fn what_needs_a_shell_is_refused() {
        for (line, wrong) in [
            ("a | b", '|'),
            ("a && b", '&'),
            ("a; b", ';'),
            ("a < b", '<'),
            ("a > b", '>'),
            ("a $B", '$'),
            ("a \"$B\"", '$'),
            ("a `b`", '`'),
            ("a \"`b`\"", '`'),
            ("a *.py", '*'),
            ("a b?.py", '?'),
            ("a b[12].py", '['),
            ("a # b", '#'),
            ("(a)", '('),
            ("~/bin/a", '~'),
            ("CI=1 a", '='),
        ] {
            assert_eq!(
                split_command(line),
                Err(CommandError::Shell(wrong)),
                "{line}"
            );
        }
        for line in ["", "  ", "''"] {
            assert_eq!(split_command(line), Err(CommandError::Empty), "{line}");
        }
        for line in ["a 'b", "a \"b"] {
            assert_eq!(split_command(line), Err(CommandError::UnclosedQuote));
        }
    }

    fn answers() -> Answers {
        let words = |words: &[&str]| words.iter().map(|w| w.to_string()).collect();
        Answers {
            lang: "ko".into(),
            test: Some((
                words(&[r#"C:\한 글\"x".exe"#, "it's", "", "a\u{7f}b"]),
                "out/결과.XML".into(),
            )),
            lint: Some(words(&["lint", "."])),
            human: words(&["pytest.ini", "**/conftest.py"]),
            owner: None,
        }
    }

    fn text(answers: &Answers, server: bool) -> String {
        let version = semver::Version::new(0, 1, 0);
        let comment = |key: &str| format!("{key} \"한 줄\"\nand = [ more");
        config_text(answers, server, &version, &comment).unwrap()
    }

    #[test]
    fn the_written_config_can_be_read_back() {
        let answers = answers();
        for server in [true, false] {
            let text = text(&answers, server);
            let config = Config::from_toml_str(&text).unwrap();
            assert_eq!(config.server, server);
            assert_eq!(config.lang.as_deref(), Some("ko"));
            assert_eq!(config.rein_raw, "=0.1.0");
            let (test, lint) = (&config.checks[0], &config.checks[1]);
            let (words, results) = answers.test.clone().unwrap();
            assert_eq!((&test.program, &test.args[..]), (&words[0], &words[1..]));
            let paths = test.results.as_ref().unwrap().paths();
            assert_eq!(paths.collect::<Vec<_>>(), [results]);
            assert_eq!(
                (test.id.as_str(), lint.id.as_str()),
                ("repo:test", "repo:lint")
            );
            assert_eq!(lint.program, "lint");
            let human: Vec<_> = config.human.iter().map(|p| p.as_str()).collect();
            assert_eq!(human, answers.human);
        }
        // Nothing but the example of a check is behind `#   `.
        let example = text(&answers, true).replace("\n#   ", "\n");
        let config = Config::from_toml_str(&example).unwrap();
        assert_eq!(config.checks.len(), 3);
        assert!(config.checks[2].sarif.is_some());
    }

    #[test]
    fn only_some_answers_are_enough() {
        let lint = Answers {
            test: None,
            human: vec![],
            ..answers()
        };
        let config = Config::from_toml_str(&text(&lint, true)).unwrap();
        assert_eq!(config.checks.len(), 1);
        let wrong = Answers {
            human: vec!["a/{b,c}".into()],
            ..answers()
        };
        let version = semver::Version::new(0, 1, 0);
        let error = config_text(&wrong, true, &version, &|_| String::new()).unwrap_err();
        assert_eq!(error.rule_id, rules::CFG_INVALID.id);
    }

    #[test]
    fn the_name_of_a_result_file_says_its_format() {
        assert_eq!(results_key("out/a.XML"), Some("junit"));
        assert_eq!(results_key("{out_dir}/a.json"), Some("test_results"));
        for path in ["out/a.txt", "xml", ""] {
            assert_eq!(results_key(path), None, "{path}");
        }
    }

    #[test]
    fn an_owner_is_what_codeowners_can_read() {
        assert_eq!(owners_text("@org/team").unwrap(), "* @org/team\n");
        for wrong in ["", "me", "@a\n* @b", "# x"] {
            let error = owners_text(wrong).expect_err(wrong);
            assert_eq!(error.message_key, "start-owner", "{wrong}");
        }
    }
}
