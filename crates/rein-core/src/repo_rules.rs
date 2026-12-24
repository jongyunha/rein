//! `rules.md`: the rules that a repository adds to those of rein. It is read
//! only if rein.toml declares `[rules] prefix`; otherwise it is just a text.

use std::path::Path;

use crate::config::{self, Config};
use crate::git::{Git, GitError};
use crate::outcome::{Detail, Finding, at_line, foreign, why};
use crate::policy::{CONFIG, RULES, read_from_worktree};
use crate::rules;

/// What keeps a rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleCheck {
    /// The ID of a check in rein.toml.
    Check(String),
    /// People look after it.
    ReviewOnly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoRule {
    pub id: String,
    pub title: String,
    pub why: String,
    pub fix: String,
    pub check: RuleCheck,
    pub docs: Option<String>,
    /// Where it begins in rules.md.
    pub line: usize,
}

/// The rules of the repository around `start_dir`, as they are in the working
/// tree, and why there are none if something is wrong with them. Nothing is
/// wrong with a folder that is in no repository or has no policy.
pub fn rules_in_force(start_dir: &Path) -> (Vec<RepoRule>, Option<Finding>) {
    let read = match Git::discover(start_dir) {
        Ok(git) => read_all(&git),
        Err(GitError::NotARepo) => Ok(vec![]),
        Err(e) => Err(e.to_finding()),
    };
    match read {
        Ok(rules) => (rules, None),
        Err(finding) => (vec![], Some(finding)),
    }
}

fn read_all(git: &Git) -> Result<Vec<RepoRule>, Finding> {
    let known = git.worktree_files().map_err(|e| e.to_finding())?;
    let Some(bytes) = read_from_worktree(git, &known, CONFIG).map_err(config::invalid)? else {
        return Ok(vec![]);
    };
    let text = std::str::from_utf8(&bytes).map_err(|e| config::invalid(foreign(e)))?;
    read_rules(git, &Config::from_toml_str(text)?)
}

/// `rules.md` in the working tree. Empty if `config` declares no prefix.
pub(crate) fn read_rules(git: &Git, config: &Config) -> Result<Vec<RepoRule>, Finding> {
    let Some(prefix) = &config.rules_prefix else {
        return Ok(vec![]);
    };
    let invalid = |detail: Detail| Finding::new(&rules::CFG_RULES, "rules-invalid").because(detail);
    let known = git.worktree_files().map_err(|e| e.to_finding())?;
    let bytes = read_from_worktree(git, &known, RULES).map_err(invalid)?;
    let Some(bytes) = bytes else {
        return Err(Finding::new(&rules::CFG_RULES, "rules-missing").param("prefix", prefix));
    };
    let text = std::str::from_utf8(&bytes).map_err(|e| invalid(foreign(e)))?;
    parse_rules(text, prefix).map_err(invalid)
}

/// A rule before all of its fields are known to be there.
struct Draft {
    id: String,
    title: String,
    line: usize,
    fields: [Option<String>; FIELDS.len()],
    /// The field that an indented line goes on with.
    open: Option<usize>,
}

const FIELDS: [&str; 4] = ["check", "why", "fix", "docs"];
const REVIEW_ONLY: &str = "review-only";

/// Reads the headings `## <prefix>-<KIND>-<NNN> <title>` and the list of
/// fields below each. Everything else is free text, as are examples in code
/// blocks and comments. An error starts with `line <n>: `.
pub fn parse_rules(text: &str, prefix: &str) -> Result<Vec<RepoRule>, Detail> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let mut rules: Vec<RepoRule> = vec![];
    let mut draft: Option<Draft> = None;
    let mut above = "";
    let mut lists = Lists::default();
    let mut lines = text.lines().enumerate().map(|(i, line)| (i + 1, line));
    while let Some((number, line)) = lines.next() {
        if let Some(end) = lists.enter(line, !above.is_empty()) {
            let start = number;
            loop {
                let Some((number, line)) = lines.next() else {
                    return Err(at_line(start, why("why-never-closed")));
                };
                if lists.is_left_by(line) {
                    return Err(at_line(
                        start,
                        why("why-closed-by-list").with("end", number),
                    ));
                }
                if lists.has(&end, line) {
                    break;
                }
            }
            above = "";
            continue;
        }
        let outdented = line.trim_start_matches(' ');
        let is_outdented = line.len() - outdented.len() <= 3;
        let above = std::mem::replace(&mut above, line.trim());
        // Markdown takes this for a heading as well.
        let underline = outdented.trim_end();
        let is_underline = !underline.is_empty() && underline.chars().all(|c| c == '-');
        if is_outdented && is_underline && belongs_to(above, prefix) {
            let line = number - 1;
            return Err(at_line(line, why("why-underlined").with("heading", above)));
        }
        if is_outdented && is_heading(outdented) {
            finish(draft.take(), &mut rules)?;
            let heading = outdented.strip_prefix("##").filter(|h| !h.starts_with('#'));
            let heading = heading.map(without_closing);
            if let Some(heading) = heading.filter(|h| belongs_to(h, prefix)) {
                let (id, title) = rule_heading(heading, prefix).map_err(|e| at_line(number, e))?;
                draft = Some(Draft {
                    id,
                    title,
                    line: number,
                    fields: Default::default(),
                    open: None,
                });
            }
        } else if let Some(rule) = &mut draft {
            read_field(rule, line).map_err(|e| at_line(number, e))?;
        }
    }
    finish(draft, &mut rules)?;
    Ok(rules)
}

fn is_heading(line: &str) -> bool {
    let rest = line.trim_start_matches('#');
    (1..=6).contains(&(line.len() - rest.len()))
        && (rest.is_empty() || rest.starts_with([' ', '\t']))
}

/// `## <heading> ##` is the same as `## <heading>`.
fn without_closing(heading: &str) -> &str {
    let heading = heading.trim();
    let open = heading.trim_end_matches('#');
    if open.is_empty() || open.ends_with(char::is_whitespace) {
        open.trim_end()
    } else {
        heading
    }
}

/// What follows the marker if `line` starts an item of a list.
fn item(line: &str) -> Option<&str> {
    let number = line.trim_start_matches(|c: char| c.is_ascii_digit());
    let rest = match line.len() - number.len() {
        0 => line.strip_prefix(['-', '*', '+']),
        1..=9 => number.strip_prefix(['.', ')']),
        _ => None,
    };
    rest.filter(|rest| rest.starts_with([' ', '\t']))
        .map(str::trim_start)
}

/// What ends a part of the text in which nothing is a rule.
enum End {
    Comment,
    /// As many of this character, or more.
    Fence(char, usize),
}

/// The items of lists around a line: the column at which the text of each
/// begins. A code block or comment in an item ends with it.
#[derive(Default)]
struct Lists(Vec<usize>);

impl Lists {
    /// Goes on with `line`. What it opens if that is a code block or a
    /// comment that goes on after it.
    fn enter(&mut self, line: &str, is_below_text: bool) -> Option<End> {
        if line.trim().is_empty() {
            return None;
        }
        let (mut column, mut text) = indented(line, 0);
        let mut around = self.0.clone();
        around.retain(|start| *start <= column);
        let is_outside = around.len() < self.0.len();
        let kept = around.len();
        let mut start = around.last().copied().unwrap_or(0);
        while column - start <= 3
            && let Some(inner) = item(text)
        {
            // `item` leaves out the space after the marker.
            let marker = text.trim_start_matches(|c: char| !c.is_whitespace());
            column += text.len() - marker.len();
            let (at, _) = indented(marker, column);
            start = if inner.is_empty() || at - column > 4 {
                column + 1
            } else {
                at
            };
            around.push(start);
            (column, text) = (at, inner);
        }
        let end = (column - start <= 3).then(|| hidden_until(text)).flatten();
        // A paragraph goes on, however its next line is indented.
        let is_text = end.is_none() && around.len() == kept && !is_heading(text);
        if !(is_outside && is_below_text && is_text) {
            self.0 = around;
        }
        end
    }

    fn start(&self) -> usize {
        self.0.last().copied().unwrap_or(0)
    }

    fn is_left_by(&self, line: &str) -> bool {
        !line.trim().is_empty() && indented(line, 0).0 < self.start()
    }

    fn has(&self, end: &End, line: &str) -> bool {
        match end {
            End::Comment => line.contains("-->"),
            End::Fence(mark, length) => {
                let (column, text) = indented(line, 0);
                let text = text.trim_end();
                column <= self.start() + 3
                    && text.len() >= *length
                    && text.chars().all(|c| c == *mark)
            }
        }
    }
}

/// The column of the first text at or after `column`, where `line` begins,
/// and that text. A tab goes to the next multiple of four.
fn indented(line: &str, mut column: usize) -> (usize, &str) {
    let text = line.trim_start_matches([' ', '\t']);
    for space in line[..line.len() - text.len()].chars() {
        column = match space {
            '\t' => (column / 4 + 1) * 4,
            _ => column + 1,
        };
    }
    (column, text)
}

/// If `text` opens a code block or a comment that goes on after its line.
fn hidden_until(text: &str) -> Option<End> {
    if let Some(comment) = text.strip_prefix("<!--") {
        return (!comment.contains("-->")).then_some(End::Comment);
    }
    let mark = text.chars().next().filter(|c| matches!(c, '`' | '~'))?;
    let info = text.trim_start_matches(mark);
    let length = text.len() - info.len();
    let is_fence = length >= 3 && !(mark == '`' && info.contains('`'));
    is_fence.then_some(End::Fence(mark, length))
}

/// Whether a heading is meant to be a rule, right or wrong.
fn belongs_to(heading: &str, prefix: &str) -> bool {
    let start = heading.get(..prefix.len());
    start.is_some_and(|s| s.eq_ignore_ascii_case(prefix))
        && heading[prefix.len()..].starts_with('-')
}

fn rule_heading(heading: &str, prefix: &str) -> Result<(String, String), Detail> {
    let (id, title) = heading
        .split_once(char::is_whitespace)
        .unwrap_or((heading, ""));
    let is_kind = |kind: &str| {
        kind.starts_with(|c: char| c.is_ascii_uppercase())
            && kind
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
    };
    let is_number = |n: &str| n.len() == 3 && n.chars().all(|c| c.is_ascii_digit());
    match id.split('-').collect::<Vec<_>>()[..] {
        [first, kind, number] if first == prefix && is_kind(kind) && is_number(number) => {}
        _ => {
            return Err(why("why-repo-rule-id")
                .with("id", id)
                .with("example", format!("{prefix}-DB-001")));
        }
    }
    if title.trim().is_empty() {
        return Err(why("why-no-title").with("id", id));
    }
    Ok((id.to_string(), title.trim().to_string()))
}

/// Takes `- <field>: <text>`, and lines that go on with it. Other text may
/// stand below a rule as well.
fn read_field(rule: &mut Draft, line: &str) -> Result<(), Detail> {
    let field = item(line).and_then(|item| item.split_once(':'));
    let field = field.map(|(name, text)| (name.trim_end(), text));
    let is_name = |name: &str| !name.is_empty() && name.chars().all(|c| c.is_ascii_alphabetic());
    if let Some((name, text)) = field.filter(|(name, _)| is_name(name)) {
        let Some(at) = FIELDS.iter().position(|field| *field == name) else {
            let known = FIELDS.join(", ");
            return Err(why("why-unknown-field")
                .with("name", name)
                .with("id", &rule.id)
                .with("known", known));
        };
        if rule.fields[at].is_some() {
            return Err(why("why-field-twice")
                .with("name", name)
                .with("id", &rule.id));
        }
        rule.fields[at] = Some(text.trim().to_string());
        rule.open = Some(at);
        return Ok(());
    }
    let goes_on = line.starts_with("  ") && !line.trim().is_empty();
    match rule.open.filter(|_| goes_on) {
        Some(at) => {
            let text = rule.fields[at].get_or_insert_default();
            if !text.is_empty() {
                text.push(' ');
            }
            text.push_str(line.trim());
        }
        None => rule.open = None,
    }
    Ok(())
}

fn finish(draft: Option<Draft>, rules: &mut Vec<RepoRule>) -> Result<(), Detail> {
    let Some(Draft {
        id,
        title,
        line,
        fields,
        ..
    }) = draft
    else {
        return Ok(());
    };
    if let Some(other) = rules.iter().find(|r| r.id == id) {
        let first = other.line;
        return Err(at_line(
            line,
            why("why-rule-twice").with("id", id).with("first", first),
        ));
    }
    let [check, reason, fix, docs] = fields.map(|text| text.filter(|t| !t.is_empty()));
    let needed = |text: Option<String>, name: &str| {
        text.ok_or_else(|| {
            let missing = why("why-field-missing").with("id", &id).with("name", name);
            at_line(line, missing)
        })
    };
    let check = needed(check, "check")?;
    rules.push(RepoRule {
        title,
        why: needed(reason, "why")?,
        fix: needed(fix, "fix")?,
        check: match check.as_str() {
            REVIEW_ONLY => RuleCheck::ReviewOnly,
            _ => RuleCheck::Check(check),
        },
        docs,
        line,
        id,
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "# Rules\n\n- why: not a rule yet\n\n## 배경\n\n- note: free text\n\n\
                       ## APP-DB-001 마이그레이션은 되돌릴 수 있어야 한다\n\n\
                       - check: app:migrations\n- why: 배포가 실패하면\n  되돌려야 한다\n\
                       - fix: down 스크립트를 더한다\n- docs: docs/db.md\n\n\
                       More about it: see below.\n\n### Example\n\n- foo: bar\n";

    fn one() -> RepoRule {
        RepoRule {
            id: "APP-DB-001".into(),
            title: "마이그레이션은 되돌릴 수 있어야 한다".into(),
            why: "배포가 실패하면 되돌려야 한다".into(),
            fix: "down 스크립트를 더한다".into(),
            check: RuleCheck::Check("app:migrations".into()),
            docs: Some("docs/db.md".into()),
            line: 9,
        }
    }

    fn parse(text: &str) -> Result<Vec<RepoRule>, String> {
        parse_rules(text, "APP").map_err(|e| e.to_string())
    }

    #[test]
    fn a_rule_is_read() {
        assert_eq!(parse(ONE), Ok(vec![one()]));
        let review = ONE.replace("app:migrations", "review-only");
        assert_eq!(parse(&review).unwrap()[0].check, RuleCheck::ReviewOnly);
        assert_eq!(parse("## APPLE-DB-001 x\n"), Ok(vec![]));
        assert_eq!(parse(""), Ok(vec![]));
    }

    /// However an editor on Windows saves it.
    #[test]
    fn line_ends_and_the_byte_order_mark_do_not_matter() {
        let windows = format!("\u{feff}{}", ONE.replace('\n', "\r\n"));
        assert_eq!(parse(&windows), Ok(vec![one()]));
        let first = &ONE[ONE.find("## APP").unwrap()..];
        assert_eq!(parse(&format!("\u{feff}{first}")).unwrap().len(), 1);
        // The last line may have no end.
        assert_eq!(
            parse(first.split("\n\nMore").next().unwrap())
                .unwrap()
                .len(),
            1
        );
    }

    #[test]
    fn examples_are_no_rules() {
        for (open, close) in [
            ("```markdown", "```"),
            ("~~~", "~~~"),
            ("````", "```\n````"),
            ("  ```", "  ```"),
            ("<!--", "-->"),
        ] {
            let text = format!("{open}\n## APP-DB-002 x\n- foo: bar\n{close}\n{ONE}");
            let found = parse(&text).unwrap_or_else(|e| panic!("{open}: {e}"));
            assert_eq!(found.len(), 1, "{open}");
            assert_eq!(found[0].id, "APP-DB-001");
        }
        // In an item of a list everything is indented.
        for (open, indent) in [
            ("- ```md", "  "),
            ("1. ~~~", "   "),
            ("  - * ```", "      "),
            ("- see\n\n  ```", "  "),
            ("- see\n  - more\n\n  ```", "  "),
            ("- see\n\n    ```", "    "),
            ("-\t```", "\t"),
            ("- see\nlazy\n  ```", "  "),
            ("- <!--", "  "),
        ] {
            let close = match open.trim_end_matches("md").chars().last() {
                Some('-') => "-->",
                Some('~') => "~~~",
                _ => "```",
            };
            let text = format!("{open}\n{indent}## APP-DB-002 x\n\n{indent}{close}\n\n{ONE}");
            let found = parse(&text).unwrap_or_else(|e| panic!("{open}: {e}"));
            assert_eq!(found.len(), 1, "{open}");
        }
        let text = format!("<!-- ## APP-DB-002 x -->\n{ONE}");
        assert_eq!(parse(&text).unwrap().len(), 1);
    }

    /// There the item ends, and with it the code block: what follows is no
    /// example.
    #[test]
    fn a_code_block_in_a_list_that_never_closes_is_an_error() {
        for (open, line) in [
            ("- ```", 1),
            ("- see\n\n  ```", 3),
            ("1. see\n\n   ~~~", 3),
            ("- see\n  - more\n\n    ```", 4),
            ("- <!--", 1),
        ] {
            let fence = if open.contains('~') { "~~~" } else { "```" };
            let end = if open.contains("<!--") { "-->" } else { fence };
            let text = format!("{open}\n  x\n\n{ONE}\n{end}\nx\n{fence}\n");
            let error = parse(&text).expect_err(open);
            assert!(
                error.starts_with(&format!("why-line line={line}: ")),
                "{error}"
            );
            assert!(error.contains("list"), "{error}");
        }
    }

    /// Markdown has more than one way to write the same thing.
    #[test]
    fn no_rule_or_field_is_lost_in_silence() {
        let expected = parse(ONE).unwrap();
        for (from, to) in [
            ("## APP", "##\tAPP"),
            ("## 배경", "##\t배경"),
            ("한다\n\n- check", "한다 ##\n\n- check"),
            ("- docs:", "+ docs:"),
            ("- docs:", "-\tdocs:"),
            ("- docs:", "- docs :"),
        ] {
            let text = ONE.replacen(from, to, 1);
            assert_ne!(text, ONE);
            assert_eq!(parse(&text), Ok(expected.clone()), "{to:?}");
        }
        let sharp = ONE.replace("한다\n\n- check", "C#\n\n- check");
        assert!(parse(&sharp).unwrap()[0].title.ends_with("C#"));
        // A line below it is no underline.
        let text = format!("Look at\nAPP-DB-001\n\n---\n\n{ONE}");
        assert_eq!(parse(&text).unwrap().len(), 1);
    }

    #[test]
    fn mistakes_are_named_with_their_line() {
        let fields = "- check: a\n- why: b\n- fix: c\n";
        let rule = |heading: &str, fields: &str| format!("intro\n\n{heading}\n\n{fields}");
        let good = rule("## APP-DB-001 x", fields);
        assert_eq!(parse(&good).unwrap().len(), 1);
        for (text, line, part) in [
            (rule("## APP-DB-1 x", fields), 3, "APP-DB-1"),
            (rule("## APP-001 x", fields), 3, "APP-001"),
            (rule("## app-db-001 x", fields), 3, "app-db-001"),
            (rule("## APP-DB-001", fields), 3, "title"),
            (rule("## APP-DB-001 x", "- check: a\n- fix: c\n"), 3, "why"),
            (
                rule("## APP-DB-001 x", "- why:\n- check: a\n- fix: c\n"),
                3,
                "why",
            ),
            (
                rule("## APP-DB-001 x", &format!("{fields}- owner: d\n")),
                8,
                "owner",
            ),
            (
                rule("## APP-DB-001 x", &format!("{fields}- why: d\n")),
                8,
                "why",
            ),
            (rule("## APP-DB-001 ##", fields), 3, "title"),
            (rule("APP-DB-001 x\n---", fields), 3, "why-underlined"),
            (format!("{good}\n{good}"), 11, "APP-DB-001"),
            (format!("{good}```\nx\n"), 8, "never"),
            (format!("{good}<!--\nx\n"), 8, "never"),
        ] {
            let error = parse(&text).expect_err(&text);
            assert!(
                error.starts_with(&format!("why-line line={line}: ")),
                "{error}\n{text}"
            );
            assert!(error.contains(part), "{error}");
        }
    }
}
