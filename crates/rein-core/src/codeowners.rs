//! CODEOWNERS as GitHub reads it. GitHub silently skips lines that it cannot
//! read; here they are errors, or rein could claim an owner that GitHub does
//! not see.

use std::path::Path;
use std::sync::LazyLock;

use globset::{GlobBuilder, GlobSet, GlobSetBuilder};
use regex::Regex;

use crate::git::RepoPath;
use crate::outcome::{Detail, at_line, foreign, why};

/// Where GitHub looks, in this order. Only the first file that exists counts.
pub const LOCATIONS: [&str; 3] = [".github/CODEOWNERS", "CODEOWNERS", "docs/CODEOWNERS"];

/// GitHub ignores files that are not smaller than this.
const MAX_BYTES: usize = 3_000_000;

static OWNER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(@[A-Za-z0-9][\w.-]*(/[A-Za-z0-9][\w.-]*)?|[^\s@#]+@[^\s@#]+)$").unwrap()
});

#[derive(Clone, Debug)]
pub struct CodeOwners {
    rules: Vec<Rule>,
}

#[derive(Clone, Debug)]
struct Rule {
    matcher: GlobSet,
    has_owner: bool,
}

impl CodeOwners {
    pub fn parse(bytes: &[u8]) -> Result<CodeOwners, Detail> {
        if bytes.len() >= MAX_BYTES {
            return Err(why("why-codeowners-size"));
        }
        let text = std::str::from_utf8(bytes).map_err(foreign)?;
        let mut rules = vec![];
        for (i, line) in text.lines().enumerate() {
            let rule = parse_line(line).map_err(|e| at_line(i + 1, e))?;
            rules.extend(rule);
        }
        Ok(CodeOwners { rules })
    }

    /// The last matching line decides, even if it names nobody.
    pub fn is_owned(&self, path: &RepoPath) -> bool {
        let path = path.to_fs_path(Path::new(""));
        let mut rules = self.rules.iter().rev();
        rules
            .find(|r| r.matcher.is_match(&path))
            .is_some_and(|r| r.has_owner)
    }
}

/// `None` for a blank line or a comment.
fn parse_line(line: &str) -> Result<Option<Rule>, Detail> {
    let line = line.trim_matches(BLANK);
    if line.is_empty() || line.starts_with('#') {
        return Ok(None);
    }
    let (pattern, rest) = split_pattern(line);
    let mut has_owner = false;
    let owners = rest.split(BLANK).filter(|t| !t.is_empty());
    for owner in owners.take_while(|t| !t.starts_with('#')) {
        if !OWNER.is_match(owner) {
            return Err(why("why-owner").with("owner", owner));
        }
        has_owner = true;
    }
    let matcher =
        matcher(pattern).map_err(|e| why("why-pattern").with("pattern", pattern).about(e))?;
    Ok(Some(Rule { matcher, has_owner }))
}

/// GitHub documents no other white space.
const BLANK: [char; 2] = [' ', '\t'];

/// The pattern ends at the first blank that has no `\` before it.
fn split_pattern(line: &str) -> (&str, &str) {
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        if BLANK.contains(&c) && !escaped {
            return line.split_at(i);
        }
        escaped = c == '\\' && !escaped;
    }
    (line, "")
}

fn matcher(pattern: &str) -> Result<GlobSet, Detail> {
    let text = pattern.replace("\\ ", " ");
    if let Some(c) = text.chars().find(|c| "![]{}\\".contains(*c)) {
        return Err(why("why-character").with("character", c));
    }
    if text.chars().any(|c| c.is_whitespace() && c != ' ') {
        return Err(why("why-white-space"));
    }
    let body = text.strip_prefix('/').unwrap_or(&text);
    let (body, is_folder) = match body.strip_suffix('/') {
        Some(body) => (body, true),
        None => (body, false),
    };
    let segments: Vec<&str> = body.split('/').collect();
    for segment in &segments {
        match *segment {
            "" | "." | ".." => return Err(why("why-segments")),
            "**" => {}
            s if s.contains("**") => return Err(why("why-double-star")),
            _ => {}
        }
    }
    // A slash anywhere but at the end ties the pattern to the root.
    let is_rooted = text.starts_with('/') || segments.len() > 1;
    let body = if is_rooted {
        body.to_string()
    } else {
        format!("**/{body}")
    };
    let below = format!("{body}/**");
    let globs = if is_folder {
        vec![below]
    } else if is_rooted && segments.last() == Some(&"*") {
        // `docs/*` stops at the files directly in the folder.
        vec![body]
    } else {
        vec![body, below]
    };
    let mut set = GlobSetBuilder::new();
    for glob in globs {
        let glob = GlobBuilder::new(&glob)
            .literal_separator(true)
            .backslash_escape(false)
            .build();
        set.add(glob.map_err(foreign)?);
    }
    set.build().map_err(foreign)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn owned(file: &str, path: &str) -> bool {
        let path = RepoPath::from_git(path.as_bytes()).unwrap();
        CodeOwners::parse(file.as_bytes()).unwrap().is_owned(&path)
    }

    #[test]
    fn patterns_mean_what_github_documents() {
        for (pattern, path, expected) in [
            ("*", "a/b.txt", true),
            ("*.js", "a/b.js", true),
            ("*.js", "a/b.jsx", false),
            ("/build/logs/", "build/logs/x/y", true),
            ("/build/logs/", "a/build/logs/x", false),
            ("docs/*", "docs/a.md", true),
            ("docs/*", "docs/b/a.md", false),
            ("docs/*", "x/docs/a.md", false),
            ("/*", "a.md", true),
            ("/*", "docs/a.md", false),
            ("apps/", "x/apps/y/z", true),
            ("apps/", "apps/y", true),
            ("apps/", "apps", false),
            ("/docs/", "docs/a/b", true),
            ("**/logs", "logs/x", true),
            ("**/logs", "deeply/nested/logs/x", true),
            ("/apps/github", "apps/github", true),
            ("/apps/github", "apps/github/x", true),
            ("/apps/github", "apps/github2", false),
            ("docs/**", "docs/a/b", true),
            ("a\\ b.txt", "a b.txt", true),
            ("a#b", "a#b", true),
            ("문서/", "문서/새 파일.md", true),
            ("/Src/", "src/a", false),
        ] {
            let line = format!("{pattern} @o\n");
            assert_eq!(owned(&line, path), expected, "{pattern} on {path}");
        }
    }

    #[test]
    fn last_match_wins_even_without_owners() {
        let file = "* @o\n/apps/ @p\n/apps/github\n";
        assert!(owned(file, "apps/x"));
        assert!(owned(file, "src/x"));
        assert!(!owned(file, "apps/github/x"));
    }

    #[test]
    fn comments_and_blank_lines() {
        let file = "# c\u{a0}c\r\n\r\n  # indented\r\n*.js\t@o #note\r\n*.md #nobody @o\r\n";
        assert!(owned(file, "a.js"));
        assert!(!owned(file, "a.md"));
        assert!(!owned("", "a.md"));
    }

    #[test]
    fn owners_are_users_teams_or_emails() {
        for owner in ["@o", "@a-b_c", "@org/team.x", "a+b@example.com", "@o @p"] {
            assert!(owned(&format!("* {owner}"), "a"), "{owner}");
        }
    }

    #[test]
    fn rejects_what_it_cannot_judge() {
        for line in [
            "!a @o",
            "[ab] @o",
            "\\#a @o",
            "a\\b @o",
            "{a,b} @o",
            "a** @o",
            "a//b @o",
            "./a @o",
            "/ @o",
            "* owner",
            "* @",
            "* @o/",
            "* @o#note",
            "* @o @p/q/r",
            // GitHub may take these for a part of the pattern or the owner.
            "*\u{a0}@o",
            "* @o\u{3000}@p",
            "\u{a0}* @o",
            "*\u{b}@o",
        ] {
            let error = CodeOwners::parse(line.as_bytes()).err();
            let error = error.unwrap_or_else(|| panic!("{line} was accepted"));
            let error = error.to_string();
            assert!(error.starts_with("why-line line=1: "), "{error}");
        }
        let error = CodeOwners::parse(b"* @o\n\n!a @o")
            .err()
            .unwrap()
            .to_string();
        assert!(error.starts_with("why-line line=3: "), "{error}");
        let error = CodeOwners::parse(b"\xff @o").err().unwrap().to_string();
        assert!(error.contains("utf-8"), "{error}");
    }

    #[test]
    fn file_of_three_megabytes_is_rejected() {
        let mut file = b"* @o\n".to_vec();
        file.resize(2_999_999, b'\n');
        assert!(CodeOwners::parse(&file).is_ok());
        file.push(b'\n');
        let error = CodeOwners::parse(&file).err().unwrap();
        assert_eq!(error.message_key, "why-codeowners-size");
    }
}
