//! What the source itself says about its tests, found with patterns that
//! the repository declares. rein knows no language: a pattern sees one line,
//! after the comments were taken out.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use regex::Regex;
use serde::Serialize;

use crate::escape_baseline::Occurrence;
use crate::git::Git;
use crate::outcome::{Detail, Finding, foreign, why};
use crate::pattern::PathPattern;
use crate::policy::worktree_policy;
use crate::redact::Redactor;
use crate::rules;
use crate::text::{readings, visible};

/// A single `[markers]` or the entries of `[[markers]]`, in declaration order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarkerGroups {
    pub groups: Vec<Markers>,
}

impl MarkerGroups {
    pub fn has_skip(&self) -> bool {
        self.groups.iter().any(|group| !group.skip.is_empty())
    }

    pub fn has_assertion(&self) -> bool {
        self.groups.iter().any(|group| !group.assertion.is_empty())
    }
}

/// Patterns that share a set of files and a comment syntax.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Markers {
    pub test_files: Vec<PathPattern>,
    pub assertion: Vec<LinePattern>,
    pub skip: Vec<LinePattern>,
    pub comment: Vec<Comment>,
}

/// A regular expression that is known by its text.
#[derive(Clone, Debug)]
pub struct LinePattern(Regex);

impl PartialEq for LinePattern {
    fn eq(&self, other: &LinePattern) -> bool {
        self.0.as_str() == other.0.as_str()
    }
}

impl Eq for LinePattern {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Comment {
    /// To the end of the line.
    Line(String),
    Block(String, String),
}

/// A test file as it is in the working tree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    /// Indices of the groups that selected this file.
    pub groups: Vec<usize>,
    pub path: String,
    /// The ways to read it, see [`readings`].
    pub readings: Vec<String>,
}

impl LinePattern {
    pub fn parse(text: &str) -> Result<LinePattern, Detail> {
        let regex = Regex::new(text).map_err(foreign)?;
        if regex.is_match("") {
            return Err(why("why-matches-all").with("pattern", text));
        }
        Ok(LinePattern(regex))
    }

    fn is_in(&self, line: &str) -> bool {
        self.0.is_match(line)
    }
}

/// Stands for what is between the two ends of a block comment.
const INSIDE: char = '…';
/// Longer ones are more likely a block comment without [`INSIDE`].
const MAX_LINE_COMMENT: usize = 3;

impl Comment {
    pub fn parse(text: &str) -> Result<Comment, Detail> {
        let is_end = |end: &str| !end.is_empty() && !end.contains(char::is_whitespace);
        if let Some((open, close)) = text.split_once(INSIDE) {
            if is_end(open) && is_end(close) && !close.contains(INSIDE) {
                return Ok(Comment::Block(open.to_string(), close.to_string()));
            }
        } else if is_end(text) && text.chars().count() <= MAX_LINE_COMMENT {
            return Ok(Comment::Line(text.to_string()));
        }
        Err(why("why-comment")
            .with("comment", text)
            .with("max", MAX_LINE_COMMENT))
    }

    fn start(&self) -> &str {
        match self {
            Comment::Line(start) | Comment::Block(start, _) => start,
        }
    }
}

/// The files that `test_files` match. None at all is an error: a typo must
/// not switch everything off that depends on them.
pub fn read_sources(git: &Git, markers: &MarkerGroups) -> Result<Vec<Source>, Finding> {
    let mut seen = vec![false; markers.groups.len()];
    let mut sources = vec![];
    for path in git.worktree_files().map_err(|e| e.to_finding())? {
        let file = path.to_fs_path(git.root());
        // Links lead to files that are listed themselves, or to elsewhere.
        let is_file = || file.symlink_metadata().is_ok_and(|m| m.is_file());
        let groups: Vec<_> = markers
            .groups
            .iter()
            .enumerate()
            .filter(|(_, group)| group.test_files.iter().any(|p| p.matches(&path)))
            .map(|(i, _)| i)
            .collect();
        if groups.is_empty() || !is_file() {
            continue;
        }
        let bytes = std::fs::read(&file).map_err(|e| {
            Finding::new(&rules::GIT_FAILED, "git-failed")
                .param("command", format!("read {}", path.display()))
                .param("stderr", e.to_string())
        })?;
        for &i in &groups {
            seen[i] = true;
        }
        sources.push(Source {
            groups,
            path: path.display(),
            readings: readings(&bytes),
        });
    }
    if let Some((markers, _)) = markers.groups.iter().zip(seen).find(|(_, seen)| !seen) {
        let patterns: Vec<&str> = markers.test_files.iter().map(PathPattern::as_str).collect();
        let finding = Finding::new(&rules::MARKERS_NO_FILES, "markers-no-files");
        return Err(finding.param("patterns", patterns.join(", ")));
    }
    Ok(sources)
}

/// Keeps every line break. A comment marker inside of a string counts too:
/// rein does not know what a string is.
pub fn strip_comments(source: &str, comment: &[Comment]) -> String {
    let mut out = String::with_capacity(source.len());
    let mut rest = source;
    while let Some(c) = rest.chars().next() {
        let starts = comment.iter().filter(|c| rest.starts_with(c.start()));
        // Of two that start alike, the longer one is meant.
        let Some(comment) = starts.max_by_key(|c| c.start().len()) else {
            // A path like "src/*.rs" starts no comment.
            let end = quoted(&out, rest).unwrap_or(c.len_utf8());
            out.push_str(&rest[..end]);
            rest = &rest[end..];
            continue;
        };
        rest = &rest[comment.start().len()..];
        match comment {
            Comment::Line(_) => {
                let end = rest.find('\n').unwrap_or(rest.len());
                let end = end - usize::from(rest[..end].ends_with('\r'));
                rest = &rest[end..];
            }
            Comment::Block(_, close) => {
                let end = rest.find(close.as_str());
                let inside = &rest[..end.unwrap_or(rest.len())];
                out.extend(inside.chars().filter(|c| *c == '\n'));
                let Some(end) = end else {
                    return out;
                };
                // What it kept apart stays apart.
                out.push(' ');
                rest = &rest[end + close.len()..];
            }
        }
    }
    out
}

/// The length of the quoted text that `rest` starts with, if it ends on the
/// same line. An apostrophe within a word is not a quote.
fn quoted(before: &str, rest: &str) -> Option<usize> {
    let mut chars = rest.char_indices().peekable();
    let (_, quote) = chars
        .next()
        .filter(|(_, c)| matches!(c, '"' | '\'' | '`'))?;
    if quote == '\'' && before.chars().next_back().is_some_and(is_word) {
        return None;
    }
    while let Some((at, c)) = chars.next() {
        match c {
            '\n' => return None,
            '\\' => {
                chars.next_if(|(_, c)| *c != '\n');
            }
            _ if c == quote => {
                let in_word = quote == '\'' && chars.peek().is_some_and(|(_, c)| is_word(*c));
                if !in_word {
                    return Some(at + c.len_utf8());
                }
            }
            _ => {}
        }
    }
    None
}

/// Each line that `skip` matches.
pub fn skip_markers(source: &Source, markers: &MarkerGroups) -> Vec<Occurrence> {
    let groups = source.groups.iter().map(|&i| &markers.groups[i]);
    let skips = groups
        .filter(|g| !g.skip.is_empty())
        .map(|g| (g.comment.as_slice(), g.skip.as_slice()));
    let found = matches(source, skips);
    let occurrence = |(line, text): (u32, &str)| Occurrence {
        path: source.path.clone(),
        rule: "skip".to_string(),
        line_text: text.to_string(),
        line: Some(line),
    };
    found.into_iter().map(occurrence).collect()
}

/// The number and the text of each line that one of `patterns` matches in any
/// reading, once.
fn matches<'a, 'p>(
    source: &'a Source,
    groups: impl Iterator<Item = (&'p [Comment], &'p [LinePattern])> + Clone,
) -> BTreeMap<u32, &'a str> {
    let mut found = BTreeMap::new();
    // Reading order decides the text hashed into the ID, regardless of group order.
    for text in &source.readings {
        for (comment, patterns) in groups.clone() {
            let stripped = strip_comments(text, comment);
            let lines = (1..).zip(text.lines().zip(stripped.lines()));
            for (at, (line, code)) in lines {
                if patterns.iter().any(|p| p.is_in(code)) {
                    found.entry(at).or_insert(line);
                }
            }
        }
    }
    found
}

/// What `[markers]` finds in the working tree, for trying its patterns.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct MarkersReport {
    /// How many files `test_files` matches.
    pub files: usize,
    pub patterns: Vec<PatternMatches>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct PatternMatches {
    /// One-based declaration number when there are multiple groups.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub group: Option<usize>,
    /// Its key in `[markers]`.
    pub kind: &'static str,
    pub pattern: String,
    pub lines: Vec<Match>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Match {
    pub path: String,
    pub line: u32,
    pub text: String,
}

/// By rein.toml as it is here, not as it is on the base. `None` if it
/// declares no `[markers]`.
pub fn markers_report(start_dir: &Path) -> Result<Option<MarkersReport>, Finding> {
    let mut redactor = Redactor::new(vec![]);
    let result = search(start_dir, &mut redactor);
    result.map_err(|mut finding| {
        redactor.redact_finding(&mut finding);
        finding
    })
}

fn search(start_dir: &Path, redactor: &mut Redactor) -> Result<Option<MarkersReport>, Finding> {
    let git = Git::discover(start_dir).map_err(|e| e.to_finding())?;
    let config = worktree_policy(&git)?.config;
    let secrets = config.redact.env.iter();
    *redactor = Redactor::new(secrets.filter_map(|n| std::env::var(n).ok()).collect());
    let Some(markers) = config.markers else {
        return Ok(None);
    };
    let sources = read_sources(&git, &markers)?;
    let mut patterns = vec![];
    for (i, group) in markers.groups.iter().enumerate() {
        let number = (markers.groups.len() > 1).then_some(i + 1);
        let files = sources.iter().filter(|s| s.groups.contains(&i));
        patterns.extend(group_patterns(group, number, files, redactor));
    }
    Ok(Some(MarkersReport {
        files: sources.len(),
        patterns,
    }))
}

fn group_patterns<'a>(
    markers: &'a Markers,
    group: Option<usize>,
    sources: impl Iterator<Item = &'a Source> + Clone,
    redactor: &'a Redactor,
) -> impl Iterator<Item = PatternMatches> {
    let kinds = [("skip", &markers.skip), ("assertion", &markers.assertion)];
    let patterns = kinds
        .into_iter()
        .flat_map(|(kind, patterns)| patterns.iter().map(move |p| (kind, p)));
    patterns.map(move |(kind, pattern)| {
        let of_source = |source| {
            let single = (markers.comment.as_slice(), std::slice::from_ref(pattern));
            let found = matches(source, std::iter::once(single));
            found.into_iter().map(|(line, text)| Match {
                path: redactor.redact(&source.path),
                line,
                text: redactor.redact_line(&visible(text.trim())),
            })
        };
        PatternMatches {
            group,
            kind,
            pattern: redactor.redact(pattern.0.as_str()),
            lines: sources.clone().flat_map(of_source).collect(),
        }
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asserts {
    Yes,
    No,
    /// Its name is in no test file.
    NotFound,
}

/// Finds the tests of a run in the source. rein knows no syntax, so a test
/// is what lies between its name and the name of the next one.
pub struct TestSources<'a> {
    names: &'a BTreeSet<String>,
    /// Each in all of its readings.
    files: Vec<(&'a Markers, Vec<TestFile>)>,
}

struct TestFile {
    /// Without comments.
    text: String,
    /// Where which name begins a test, once somebody asked.
    begins: Option<Vec<(usize, String)>>,
}

impl<'a> TestSources<'a> {
    /// `names` are those of every test that ran.
    pub fn new(
        sources: &[Source],
        names: &'a BTreeSet<String>,
        markers: &'a MarkerGroups,
    ) -> TestSources<'a> {
        let mut files = vec![];
        for source in sources {
            for &i in &source.groups {
                let group = &markers.groups[i];
                if group.assertion.is_empty() {
                    continue;
                }
                let readings = source.readings.iter().map(|text| TestFile {
                    text: strip_comments(text, &group.comment),
                    begins: None,
                });
                files.push((group, readings.collect()));
            }
        }
        TestSources { names, files }
    }

    /// One assertion in any test of this name is enough.
    pub fn asserts(&mut self, name: &str) -> Asserts {
        let mut result = Asserts::NotFound;
        for (markers, readings) in &mut self.files {
            // The first reading that has the test speaks for the file.
            let found = readings
                .iter_mut()
                .map(|text| text.asserts(name, self.names, markers));
            match found.into_iter().find(|a| *a != Asserts::NotFound) {
                Some(Asserts::Yes) => return Asserts::Yes,
                Some(found) => result = found,
                None => {}
            }
        }
        result
    }
}

impl TestFile {
    fn asserts(&mut self, name: &str, names: &BTreeSet<String>, markers: &Markers) -> Asserts {
        let Some((form, _)) = spelled(&self.text, name) else {
            return Asserts::NotFound;
        };
        let begins = self.begins.get_or_insert_with(|| begins(&self.text, names));
        let mut result = Asserts::NotFound;
        for (i, (at, _)) in begins.iter().enumerate().filter(|(_, b)| b.1 == form) {
            result = Asserts::No;
            let start = at + form.len();
            let mut others = begins[i..].iter().filter(|(_, other)| other != form);
            let next = others.find(|(at, _)| *at >= start);
            let end = next.map_or(self.text.len(), |(at, _)| *at);
            let mut lines = self.text[start..end].lines();
            if lines.any(|line| markers.assertion.iter().any(|p| p.is_in(line))) {
                return Asserts::Yes;
            }
        }
        result
    }
}

/// The best form of `name` that `text` has, and where.
fn spelled<'a>(text: &str, name: &'a str) -> Option<(&'a str, Vec<usize>)> {
    let forms = forms(name).into_iter();
    let mut found = forms.map(|form| (form, positions(text, form)));
    found.find(|(_, places)| !places.is_empty())
}

/// How the source may spell the name of a test, best first: as reported,
/// without the modules around it, and without its parameters.
fn forms(name: &str) -> Vec<&str> {
    let head = name.find(['[', '(']).unwrap_or(name.len());
    let start = name[..head].rfind("::").map_or(0, |at| at + 2);
    let mut forms = vec![name, &name[start..], name[start..head].trim_end()];
    forms.retain(|form| !form.is_empty());
    forms.dedup();
    forms
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Where `name` stands in `text`, but not as a part of a longer word.
fn positions(text: &str, name: &str) -> Vec<usize> {
    let glued = |a: Option<char>, b: Option<char>| a.is_some_and(is_word) && b.is_some_and(is_word);
    let found = text.match_indices(name).map(|(at, _)| at);
    let is_whole = |at: &usize| {
        let (before, after) = (&text[..*at], &text[at + name.len()..]);
        !glued(before.chars().next_back(), name.chars().next())
            && !glued(name.chars().next_back(), after.chars().next())
    };
    found.filter(is_whole).collect()
}

/// What stands right before `at` on its line: the last word, or the signs
/// after it, such as `fn` or `("`.
fn lead(text: &str, at: usize) -> &str {
    let line = text[..at].rfind('\n').map_or(0, |end| end + 1);
    let before = text[line..at].trim_end();
    let Some(last) = before.chars().next_back() else {
        return "";
    };
    let same = |c: char| !c.is_whitespace() && is_word(c) == is_word(last);
    let start = before.trim_end_matches(same).len();
    &before[start..]
}

/// Where the tests `names` begin in `text`, in order. A name also stands
/// where something else is called like it. A test begins where its name
/// follows a word or a quote, as in `fn add` or `it("adds"`, before any other
/// place, and then where it follows what most of the names follow.
fn begins(text: &str, names: &BTreeSet<String>) -> Vec<(usize, String)> {
    let found: BTreeMap<&str, Vec<usize>> = names.iter().filter_map(|n| spelled(text, n)).collect();
    let places = found
        .iter()
        .flat_map(|(form, places)| places.iter().map(move |at| (*at, *form)));
    let mut places: Vec<(usize, &str)> = places.collect();
    places.sort_by_key(|(at, form)| (*at, std::cmp::Reverse(form.len())));
    // Within a longer name, it is the longer one that is meant.
    let mut covered = 0;
    places.retain(|(at, form)| {
        let end = at + form.len();
        let is_inside = end <= covered;
        covered = covered.max(end);
        !is_inside
    });
    let mut leads: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    let mut by_form: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (at, form) in places {
        leads.entry(lead(text, at)).or_default().insert(form);
        by_form.entry(form).or_default().push(at);
    }
    let rank = |lead: &str| {
        let last = lead.chars().next_back();
        let names_it = last.is_some_and(|c| is_word(c) || matches!(c, '"' | '\'' | '`'));
        (names_it, leads[lead].len())
    };
    let mut begins = vec![];
    for (form, places) in &by_form {
        let own = places.iter().map(|at| lead(text, *at));
        // The first of equals.
        let best = own.rev().max_by_key(|lead| rank(lead));
        let places = places.iter().filter(|at| Some(lead(text, **at)) == best);
        begins.extend(places.map(|at| (*at, form.to_string())));
    }
    begins.sort();
    begins
}

#[cfg(test)]
mod tests {
    use super::*;

    fn comments(texts: &[&str]) -> Vec<Comment> {
        texts.iter().map(|t| Comment::parse(t).unwrap()).collect()
    }

    fn stripped(source: &str) -> String {
        strip_comments(source, &comments(&["//", "/*…*/"]))
    }

    #[test]
    fn comments_do_not_count() {
        for (source, expected) in [
            ("a // b\nc", "a \nc"),
            ("a // b\r\nc", "a \r\nc"),
            ("a /* b */ c", "a   c"),
            // What stood apart stays apart.
            ("a/*b*/c", "a c"),
            ("a /* b\nc */ d", "a \n  d"),
            ("a /* b // c */ d", "a   d"),
            ("a // b /* c\nd", "a \nd"),
            ("a /*/ b */ c", "a   c"),
            ("a /* b\nc // */\nd /* e\nf\n", "a \n \nd \n\n"),
            ("한글 // 주석\n글", "한글 \n글"),
            ("", ""),
        ] {
            assert_eq!(stripped(source), expected, "{source:?}");
        }
        // Not inside of a string, or a path would hide the rest of the file.
        for source in ["glob(\"src/*.rs\")\n@Skip", "x('http://a')", "y(`a/*`)"] {
            assert_eq!(stripped(source), source);
        }
        assert_eq!(
            stripped("f(\"a\") // b\ng(\"c/*\") /* d */"),
            "f(\"a\") \ng(\"c/*\")  "
        );
        assert_eq!(strip_comments("a // b", &[]), "a // b");
        // The longer one of two that start alike.
        for texts in [["--", "--[[…]]"], ["--[[…]]", "--"]] {
            let found = strip_comments("a --[[ b\nc ]] d -- e", &comments(&texts));
            assert_eq!(found, "a \n  d ");
        }
    }

    #[test]
    fn line_numbers_survive() {
        let source = "a\n/* b\n\r\n c */\n// d\n\ne /* f";
        let lines = |text: &str| text.matches('\n').count();
        assert_eq!(lines(&stripped(source)), lines(source));
        assert_eq!(stripped(source).lines().nth(6), Some("e "));
    }

    fn markers(skip: &[&str]) -> MarkerGroups {
        let patterns = skip.iter().map(|p| LinePattern::parse(p).unwrap());
        MarkerGroups {
            groups: vec![Markers {
                test_files: vec![PathPattern::parse("**").unwrap()],
                assertion: vec![],
                skip: patterns.collect(),
                comment: comments(&["//"]),
            }],
        }
    }

    #[test]
    fn two_patterns_on_one_line_count_once() {
        let source = Source {
            groups: vec![0],
            path: "tests/a b.x".into(),
            readings: vec!["@Skip xit(1) // why\nit(2) // @Skip\n  xit(3)\n".into()],
        };
        let found = skip_markers(&source, &markers(&["@Skip", r"\bxit\("]));
        let expected = |line: u32, line_text: &str| Occurrence {
            path: "tests/a b.x".into(),
            rule: "skip".into(),
            line_text: line_text.into(),
            line: Some(line),
        };
        // With the comment: the reason may not change unseen.
        let expected = [expected(1, "@Skip xit(1) // why"), expected(3, "  xit(3)")];
        assert_eq!(found, expected);
        assert_eq!(skip_markers(&source, &markers(&[])), []);
    }

    /// What `name` asserts among the tests `names` in these files.
    fn asserts_in(files: &[&str], names: &[&str], name: &str) -> Asserts {
        let mut markers = markers(&[]);
        markers.groups[0].assertion = vec![LinePattern::parse(r"\bassert").unwrap()];
        let source = |text: &&str| Source {
            groups: vec![0],
            path: "t".into(),
            readings: vec![text.to_string()],
        };
        let sources: Vec<Source> = files.iter().map(source).collect();
        let names = names.iter().map(|n| n.to_string()).collect();
        TestSources::new(&sources, &names, &markers).asserts(name)
    }

    #[test]
    fn the_region_ends_at_the_next_test() {
        let text = "fn a() {\n}\nfn b() {\n  assert!(x)\n}\nfn c() { assert!(y) }\nfn d() {}\n";
        let names = ["a", "m::b", "c", "d"];
        for (name, expected) in [
            ("a", Asserts::No),
            ("m::b", Asserts::Yes),
            ("c", Asserts::Yes),
            ("d", Asserts::No),
            ("e", Asserts::NotFound),
        ] {
            assert_eq!(asserts_in(&[text], &names, name), expected, "{name}");
        }
        // The next name may be on the same line.
        let line = "fn a() {} fn b() { assert!(x) }";
        assert_eq!(asserts_in(&[line], &names, "a"), Asserts::No);
    }

    /// Tests are often called like what they call.
    #[test]
    fn a_call_is_not_where_a_test_begins() {
        let text = "use x::{add, parse};\nfn add() {\n  let y = parse(1);\n  assert!(y)\n}\n\
                    fn parse() {\n  add(1);\n}\nfn last() {}\n";
        let names = ["add", "parse", "last"];
        assert_eq!(asserts_in(&[text], &names, "add"), Asserts::Yes);
        assert_eq!(asserts_in(&[text], &names, "parse"), Asserts::No);
        let text = "it('adds', () => { assert(add(1)) })\ntest('is parsed', () => {})\n";
        let names = ["adds", "is parsed"];
        assert_eq!(asserts_in(&[text], &names, "adds"), Asserts::Yes);
        assert_eq!(asserts_in(&[text], &names, "is parsed"), Asserts::No);
    }

    #[test]
    fn a_name_that_contains_another_is_a_test_of_its_own() {
        let text = "it('adds twice', () => { assert(1) })\nit('adds', () => {})\nit('it adds', () => {})\n";
        let names = ["adds", "adds twice", "it adds"];
        for (name, expected) in [
            ("adds twice", Asserts::Yes),
            ("adds", Asserts::No),
            ("it adds", Asserts::No),
        ] {
            assert_eq!(asserts_in(&[text], &names, name), expected, "{name}");
        }
    }

    /// However many of the names are called in the same way.
    #[test]
    fn a_call_lends_no_assertion() {
        let text = "fn add() {}\nfn parse() {\n  assert_eq!(parse(1), 1);\n  assert_eq!(add(1), 2);\n  assert!(ok());\n}\n";
        assert_eq!(asserts_in(&[text], &["add", "parse"], "add"), Asserts::No);
        let text = "fn insert() {}\nfn b() {\n  x.insert(1); x.get(2); x.len(); x.pop();\n  assert!(x)\n}\n";
        let names = ["insert", "b", "get", "len", "pop"];
        assert_eq!(asserts_in(&[text], &names, "insert"), Asserts::No);
        let text = "fn add() { let p = parse(1); assert!(p) }\nfn parse() { let a = add(1); let b = parse(2); assert!(b) }\n";
        for name in ["add", "parse"] {
            assert_eq!(
                asserts_in(&[text], &["add", "parse"], name),
                Asserts::Yes,
                "{name}"
            );
        }
    }

    #[test]
    fn each_file_may_spell_a_name_in_its_own_way() {
        let files = [
            "mod parse { fn empty() { assert!(x) } }",
            "run(\"parse::empty\")",
        ];
        let name = "parse::empty";
        assert_eq!(asserts_in(&files, &[name], name), Asserts::Yes);
    }

    #[test]
    fn parameterized_names_are_found() {
        let text = "def test_x(a):\n  assert a\nfn ac_001_x() { assert!(1) }\nvoid x(int a) { assert(a); }\n";
        for name in [
            "test_x[1-a]",
            "test_x[a::b]",
            "m::sub::ac_001_x",
            "x(int) [1]",
            "x",
        ] {
            assert_eq!(asserts_in(&[text], &[name], name), Asserts::Yes, "{name}");
        }
        assert_eq!(asserts_in(&[text], &["m::"], "m::"), Asserts::NotFound);
        assert_eq!(asserts_in(&[text], &["[1]"], "[1]"), Asserts::NotFound);
    }

    #[test]
    fn one_assertion_in_any_file_is_enough() {
        let files = ["fn a() {}", "fn a() { assert!(1) }"];
        assert_eq!(asserts_in(&files, &["a"], "a"), Asserts::Yes);
        assert_eq!(asserts_in(&files[..1], &["a"], "a"), Asserts::No);
        assert_eq!(asserts_in(&[], &["a"], "a"), Asserts::NotFound);
    }

    #[test]
    fn a_name_inside_a_longer_name_is_not_it() {
        let text = "fn locks_twice() { assert!(1) }\nfn relocks() { assert!(1) }";
        assert_eq!(asserts_in(&[text], &["locks"], "locks"), Asserts::NotFound);
        let text = "fn 잠금해제() { assert!(1) }\nfn 잠금() {}";
        assert_eq!(asserts_in(&[text], &["잠금"], "잠금"), Asserts::No);
    }

    #[test]
    fn declared_patterns_are_checked() {
        assert_eq!(Comment::parse("#"), Ok(Comment::Line("#".into())));
        let block = Comment::Block("/*".into(), "*/".into());
        assert_eq!(Comment::parse("/*…*/"), Ok(block));
        for wrong in [
            "",
            " ",
            "/**/",
            "/* */",
            "/*...*/",
            "…*/",
            "/*…",
            "a…b…c",
            "/ /",
        ] {
            assert!(Comment::parse(wrong).is_err(), "{wrong:?}");
        }
        assert!(LinePattern::parse(r"\bassert\w*!").is_ok());
        // The last ones are on every line.
        for wrong in ["(", "", "x*", "^"] {
            assert!(LinePattern::parse(wrong).is_err(), "{wrong:?}");
        }
    }
}
