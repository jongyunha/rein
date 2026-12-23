//! Files that people must review: whether each has an owner, and which of
//! them this change touches.

use crate::config::CheckDecl;
use crate::git::{Change, Git, RepoPath};
use crate::outcome::{Finding, listed};
use crate::pattern::PathPattern;
use crate::policy::{Policy, PolicySource, is_policy_file};
use crate::rules;

/// Always human, with everything below them, besides the policy files.
/// rein.toml can add to this list but not shorten it.
const ALWAYS: [&str; 6] = [
    "TRUST.md",
    "contracts",
    ".github",
    ".claude",
    ".codex",
    ".cursor",
];

/// Linux gives up on longer chains of links as well.
const MAX_LINKS: usize = 40;

/// `changes` are those of the whole change set.
pub fn ownership_findings(
    git: &Git,
    policy: &Policy,
    changes: &[Change],
) -> Result<Vec<Finding>, Finding> {
    let mut files = git.worktree_files().map_err(|e| e.to_finding())?;
    let human = Human::new(git, policy, &files);
    let mut findings = vec![];
    let mut report = |finding: Finding, paths: Vec<&RepoPath>| {
        if !paths.is_empty() {
            let paths: Vec<String> = paths.iter().map(|p| p.display()).collect();
            let finding = finding.param("count", paths.len().to_string());
            findings.push(finding.param("paths", listed(paths)));
        }
    };

    let missing = policy.missing.iter().filter(|p| human.contains(p));
    report(
        Finding::new(&rules::POL_BEHIND, "pol-behind-base"),
        missing.collect(),
    );
    if policy.config.server {
        files.retain(|p| human.contains(p));
        let is_new = policy.source == PolicySource::Bootstrap;
        let missing = |key: &str| Finding::new(&rules::OWN_MISSING, key);
        let finding = match &policy.owners {
            None if is_new => missing("own-no-codeowners-yet"),
            None => missing("own-no-codeowners"),
            Some((location, owners)) => {
                files.retain(|p| !owners.is_owned(p));
                let key = if is_new {
                    "own-unowned-yet"
                } else {
                    "own-unowned"
                };
                missing(key).param("file", location)
            }
        };
        report(finding, files.iter().collect());
    }
    let changed = changes.iter().map(|c| &c.path);
    report(
        Finding::new(&rules::NOTE_HUMAN_REVIEW, "note-human-review"),
        changed.filter(|p| human.contains(p)).collect(),
    );
    Ok(findings)
}

/// Which paths people must review.
struct Human<'a> {
    git: &'a Git,
    patterns: &'a [PathPattern],
    /// The programs of the checks, which decide the verdict as much as
    /// rein.toml does, and whatever links at human paths lead to.
    others: Vec<RepoPath>,
}

impl<'a> Human<'a> {
    fn new(git: &'a Git, policy: &'a Policy, files: &[RepoPath]) -> Human<'a> {
        let mut human = Human {
            git,
            patterns: &policy.config.human,
            others: policy.config.checks.iter().filter_map(program_of).collect(),
        };
        let links = files.iter().filter_map(|link| {
            let target = std::fs::read_link(link.to_fs_path(git.root())).ok()?;
            let mut target = target.into_os_string().into_encoded_bytes();
            if cfg!(windows) {
                target
                    .iter_mut()
                    .filter(|b| **b == b'\\')
                    .for_each(|b| *b = b'/');
            }
            Some((link, target))
        });
        let links: Vec<(&RepoPath, Vec<u8>)> = links.collect();
        // A link may lead to the next one.
        for _ in 0..MAX_LINKS {
            let mut found = vec![];
            for (link, target) in &links {
                let from = [link.as_bytes(), b"/.."].concat();
                if human.is_or_is_below(link) {
                    found.extend(resolve(&from, target));
                }
                for other in human.others.iter().filter(|o| is_below(o, link)) {
                    let rest = &other.as_bytes()[link.as_bytes().len()..];
                    found.extend(resolve(&from, &[target, rest].concat()));
                }
            }
            found.retain(|path| !human.others.contains(path));
            if found.is_empty() {
                break;
            }
            found.sort();
            found.dedup();
            human.others.extend(found);
        }
        human
    }

    fn contains(&self, path: &RepoPath) -> bool {
        // A link or submodule on the way to a human file replaces it.
        self.is_or_is_below(path) || self.others.iter().any(|other| is_below(other, path))
    }

    fn is_or_is_below(&self, path: &RepoPath) -> bool {
        is_policy_file(path)
            || ALWAYS.iter().any(|name| is_at(path, name))
            || self.patterns.iter().any(|p| self.matches(p, path))
            || self.others.iter().any(|o| o == path || is_below(path, o))
    }

    /// `ops/**` is also about `ops` itself if that is not a folder of files
    /// but a link or a submodule.
    fn matches(&self, pattern: &PathPattern, path: &RepoPath) -> bool {
        let is_file = || {
            let meta = path.to_fs_path(self.git.root()).symlink_metadata();
            meta.is_ok_and(|m| m.is_file())
        };
        pattern.matches(path)
            || RepoPath::from_git(&[path.as_bytes(), b"/x"].concat())
                .is_ok_and(|below| pattern.matches(&below) && !is_file())
    }
}

/// The empty path is the whole repository.
fn is_below(path: &RepoPath, folder: &RepoPath) -> bool {
    folder.as_bytes().is_empty() || path.starts_with_dir(folder.as_bytes())
}

/// Whether `path` is `name` or below it, in any letter case: on macOS and
/// Windows `.Claude` is `.claude`.
fn is_at(path: &RepoPath, name: &str) -> bool {
    let (path, name) = (path.as_bytes(), name.as_bytes());
    path.len() >= name.len()
        && path[..name.len()].eq_ignore_ascii_case(name)
        && matches!(path.get(name.len()), None | Some(b'/'))
}

fn program_of(check: &CheckDecl) -> Option<RepoPath> {
    repo_path(check.cwd.as_deref(), &check.program)
}

/// `None` for a program that is looked up on PATH or is not in the
/// repository.
fn repo_path(cwd: Option<&str>, program: &str) -> Option<RepoPath> {
    let is_separator = std::path::is_separator;
    if !program.contains(is_separator) || std::path::Path::new(program).has_root() {
        return None;
    }
    let slashes = |text: &str| text.replace(is_separator, "/");
    let cwd = slashes(cwd.unwrap_or_default());
    let path = resolve(cwd.as_bytes(), slashes(program).as_bytes())?;
    (!path.as_bytes().is_empty()).then_some(path)
}

/// `path` as seen from the folder `from` of the repository; `None` if it is
/// not in the repository.
fn resolve(from: &[u8], path: &[u8]) -> Option<RepoPath> {
    if path.starts_with(b"/") {
        return None;
    }
    let is_slash = |b: &u8| *b == b'/';
    let mut segments: Vec<&[u8]> = vec![];
    for segment in from.split(is_slash).chain(path.split(is_slash)) {
        match segment {
            b"" | b"." => {}
            b".." => {
                segments.pop()?;
            }
            name => segments.push(name),
        }
    }
    RepoPath::from_git(&segments.join(&b'/')).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn program(cwd: Option<&str>, program: &str) -> Option<String> {
        repo_path(cwd, program).map(|p| p.display())
    }

    #[test]
    fn program_outside_the_repository_is_not_a_human_file() {
        for name in ["cargo", "/bin/sh", "../x", "a/../../x", "./"] {
            assert_eq!(program(None, name), None, "{name}");
        }
        assert_eq!(program(Some("a"), "../../x"), None);
    }

    #[cfg(unix)]
    #[test]
    fn link_targets_keep_unusual_names() {
        let target = |path: &[u8]| resolve(b"a/link/..", path).unwrap();
        assert_eq!(target(b"../x\\y").as_bytes(), b"x\\y");
        assert_eq!(target(b"\xff/b").as_bytes(), b"a/\xff/b");
        assert_eq!(target(b"..").as_bytes(), b"");
        assert!(resolve(b"a/link/..", b"/a").is_none());
        assert!(resolve(b"a/link/..", b"../..").is_none());
    }

    #[test]
    fn program_paths_are_resolved_from_the_working_folder() {
        let is = |cwd, name, expected: &str| {
            assert_eq!(program(cwd, name).as_deref(), Some(expected));
        };
        is(None, "./tools/check.sh", "tools/check.sh");
        is(None, "a/../b", "b");
        is(Some("svc"), "./check", "svc/check");
        is(Some("svc/api"), "../check", "svc/check");
        is(Some("./svc/"), "bin/check", "svc/bin/check");
    }
}
