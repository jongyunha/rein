//! The one path pattern grammar of rein: the subset that CODEOWNERS files
//! can also express. Patterns match whole repository paths from the root.

use std::path::Path;

use globset::{GlobBuilder, GlobMatcher};

use crate::git::RepoPath;
use crate::outcome::{Detail, foreign, why};

/// `*` and `?` stay within one path segment; `**` is a whole segment.
#[derive(Clone, Debug)]
pub struct PathPattern {
    text: String,
    matcher: GlobMatcher,
}

impl PathPattern {
    pub fn parse(text: &str) -> Result<PathPattern, Detail> {
        let bad = |detail: Detail| Err(why("why-pattern").with("pattern", text).about(detail));
        if text.is_empty() {
            return bad(why("why-empty"));
        }
        if let Some(c) = text.chars().find(|c| "!{}[]\\".contains(*c)) {
            return bad(why("why-character").with("character", c));
        }
        for segment in text.split('/') {
            match segment {
                "" => return bad(why("why-slashes")),
                "." | ".." => return bad(why("why-dots")),
                "**" => {}
                s if s.contains("**") => return bad(why("why-double-star")),
                _ => {}
            }
        }
        // Same meaning on every platform.
        let glob = GlobBuilder::new(text)
            .literal_separator(true)
            .backslash_escape(false)
            .build()
            .map_err(foreign)?;
        Ok(PathPattern {
            text: text.to_string(),
            matcher: glob.compile_matcher(),
        })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    pub fn matches(&self, path: &RepoPath) -> bool {
        self.matcher.is_match(path.to_fs_path(Path::new("")))
    }

    /// Covers the whole repository or a whole top-level folder.
    pub fn is_broad(&self) -> bool {
        let mut segments = self.text.split('/');
        if segments.next() == Some("**") {
            return true;
        }
        let rest: Vec<&str> = segments.collect();
        rest.contains(&"**") && rest.iter().all(|s| matches!(*s, "*" | "**"))
    }
}

/// The text decides everything else.
impl PartialEq for PathPattern {
    fn eq(&self, other: &PathPattern) -> bool {
        self.text == other.text
    }
}

impl Eq for PathPattern {}

#[cfg(test)]
mod tests {
    use super::*;

    fn path(bytes: &[u8]) -> RepoPath {
        RepoPath::from_git(bytes).unwrap()
    }

    #[test]
    fn matches_from_the_root_and_stops_at_slashes() {
        for (pattern, file, expected) in [
            ("src/auth/**", "src/auth/a/b.rs", true),
            ("src/auth/**", "src/auth", false),
            ("src/*.rs", "src/a.rs", true),
            ("src/*.rs", "src/a/b.rs", false),
            ("*.md", "docs/a.md", false),
            ("**/*.md", "docs/a.md", true),
            ("**/*.md", "a.md", true),
            ("문서/**", "문서/새 파일.md", true),
            ("a?c", "abc", true),
            ("a?c", "a/c", false),
            ("Src/**", "src/a", false),
        ] {
            let parsed = PathPattern::parse(pattern).unwrap();
            assert_eq!(parsed.as_str(), pattern);
            let got = parsed.matches(&path(file.as_bytes()));
            assert_eq!(got, expected, "{pattern} on {file}");
        }
    }

    #[test]
    fn rejects_syntax_outside_the_subset() {
        for text in [
            "", "!a", "{a,b}", "a[0]", "a\\b", "/a", "a/", "a//b", "./a", "a/../b", "a**", "**b/c",
        ] {
            assert!(PathPattern::parse(text).is_err(), "{text:?} was accepted");
        }
    }

    #[test]
    fn broad_patterns() {
        let broad = |t: &str| PathPattern::parse(t).unwrap().is_broad();
        for text in ["**", "**/*.rs", "src/**", "*/**", "src/**/*"] {
            assert!(broad(text), "{text}");
        }
        for text in ["src/auth/**", "src/*", "README.md", "src/**/x.rs"] {
            assert!(!broad(text), "{text}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn matches_paths_that_are_not_utf8() {
        let pattern = PathPattern::parse("src/**").unwrap();
        assert!(pattern.matches(&path(b"src/\xff.txt")));
    }
}
