//! The git layer. Paths stay bytes end to end: git output is never decoded
//! lossily, so unusual file names are judged exactly like ordinary ones.

use std::collections::BTreeSet;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde::{Deserialize, Serialize};

use crate::outcome::Finding;
use crate::rules;

/// rein writes run output here; it is never part of what is judged.
/// Settings such as `ignore = all` in `.gitmodules` must not hide changes.
const ALL_SUBMODULES: &str = "--ignore-submodules=none";
const REIN_OUT_DIR: &[u8] = b".rein/out";

/// What git sets for a hook, or a caller for one command. It would lead git
/// back to the repository of the user, or change what a command does.
pub const REPOSITORY_ENV: &[&str] = &[
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_AUTHOR_DATE",
    "GIT_COMMITTER_DATE",
    "GIT_COMMON_DIR",
    "GIT_CONFIG",
    "GIT_CONFIG_COUNT",
    "GIT_CONFIG_PARAMETERS",
    "GIT_DIR",
    "GIT_GLOB_PATHSPECS",
    "GIT_GRAFT_FILE",
    "GIT_ICASE_PATHSPECS",
    "GIT_IMPLICIT_WORK_TREE",
    "GIT_INDEX_FILE",
    // Up to git 2.39.
    "GIT_INTERNAL_SUPER_PREFIX",
    "GIT_LITERAL_PATHSPECS",
    "GIT_NAMESPACE",
    "GIT_NOGLOB_PATHSPECS",
    "GIT_NO_REPLACE_OBJECTS",
    "GIT_OBJECT_DIRECTORY",
    "GIT_PREFIX",
    "GIT_QUARANTINE_PATH",
    "GIT_REPLACE_REF_BASE",
    "GIT_SHALLOW_FILE",
    "GIT_WORK_TREE",
];

/// A repository-relative path as git reports it (`/`-separated bytes).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RepoPath(Vec<u8>);

impl RepoPath {
    /// On Windows git emits UTF-8; anything else is rejected up front so
    /// that `to_fs_path` cannot fail later.
    pub fn from_git(bytes: &[u8]) -> Result<RepoPath, GitError> {
        #[cfg(not(unix))]
        if std::str::from_utf8(bytes).is_err() {
            return Err(GitError::NonUtf8Path(
                String::from_utf8_lossy(bytes).into_owned(),
            ));
        }
        Ok(RepoPath(bytes.to_vec()))
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.0
    }

    #[cfg(unix)]
    pub fn to_fs_path(&self, root: &Path) -> PathBuf {
        use std::os::unix::ffi::OsStrExt;
        root.join(std::ffi::OsStr::from_bytes(&self.0))
    }

    #[cfg(not(unix))]
    pub fn to_fs_path(&self, root: &Path) -> PathBuf {
        // Validated as UTF-8 in `from_git`.
        root.join(String::from_utf8_lossy(&self.0).as_ref())
    }

    /// Lossy text for display and JSON only; never use it to reach a file.
    pub fn display(&self) -> String {
        String::from_utf8_lossy(&self.0).into_owned()
    }

    pub fn starts_with_dir(&self, dir: &[u8]) -> bool {
        self.0.len() > dir.len() && self.0.starts_with(dir) && self.0[dir.len()] == b'/'
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    TypeChanged,
    Untracked,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    pub path: RepoPath,
    pub kind: ChangeKind,
}

#[derive(Debug, thiserror::Error)]
pub enum GitError {
    #[error("git was not found on PATH")]
    NotFound,
    #[error("not inside a git repository")]
    NotARepo,
    #[error("git {command} failed: {stderr}")]
    Command { command: String, stderr: String },
    #[error("the push is from {0}, not from the repository of this folder")]
    Elsewhere(String),
    #[error("path is not valid UTF-8: {0}")]
    NonUtf8Path(String),
}

impl GitError {
    pub fn to_finding(&self) -> Finding {
        match self {
            GitError::NotFound => Finding::new(&rules::GIT_FAILED, "git-not-found"),
            GitError::NotARepo => Finding::new(&rules::GIT_FAILED, "git-not-a-repo"),
            GitError::Command { command, stderr } => Finding::new(&rules::GIT_FAILED, "git-failed")
                .param("command", format!("git {command}"))
                .param("stderr", stderr.clone()),
            GitError::Elsewhere(path) => {
                Finding::new(&rules::GIT_FAILED, "git-elsewhere").param("path", path)
            }
            GitError::NonUtf8Path(_) => Finding::new(&rules::GIT_FAILED, "git-failed")
                .param("command", "git")
                .param("stderr", self.to_string()),
        }
    }
}

#[derive(Clone, Debug)]
pub struct Git {
    root: PathBuf,
    env_remove: &'static [&'static str],
}

fn command(dir: &Path, env_remove: &[&str], args: &[&str]) -> Command {
    let mut cmd = Command::new("git");
    cmd.current_dir(dir)
        .args(["-c", "core.quotepath=false", "-c", "color.ui=never"])
        .args(args)
        .env("LC_ALL", "C")
        // Do not contend for the index lock with a concurrent run.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .stdin(Stdio::null());
    for name in env_remove {
        cmd.env_remove(name);
    }
    cmd
}

fn io_error(args: &[&str], e: &std::io::Error) -> GitError {
    GitError::Command {
        command: args.join(" "),
        stderr: e.to_string(),
    }
}

fn output_in(dir: &Path, env_remove: &[&str], args: &[&str]) -> Result<Output, GitError> {
    command(dir, env_remove, args).output().map_err(|e| {
        // A missing working directory also reports NotFound.
        if e.kind() == std::io::ErrorKind::NotFound && dir.is_dir() {
            GitError::NotFound
        } else {
            io_error(args, &e)
        }
    })
}

fn command_error(args: &[&str], out: &Output) -> GitError {
    GitError::Command {
        command: args.join(" "),
        stderr: String::from_utf8_lossy(&out.stderr).trim().to_string(),
    }
}

fn trim_newline(mut bytes: Vec<u8>) -> Vec<u8> {
    if bytes.last() == Some(&b'\n') {
        bytes.pop();
        if bytes.last() == Some(&b'\r') {
            bytes.pop();
        }
    }
    bytes
}

fn text(bytes: Vec<u8>) -> String {
    String::from_utf8_lossy(&trim_newline(bytes)).into_owned()
}

/// Takes one `<oid> blob <size>\n<content>\n` record off `rest`.
fn next_blob(rest: &mut &[u8]) -> Option<Vec<u8>> {
    let end = rest.iter().position(|b| *b == b'\n')?;
    let header = std::str::from_utf8(&rest[..end]).ok()?;
    // Anything else, such as `<name> missing`, is not a file.
    let [_, "blob", size] = header.split(' ').collect::<Vec<_>>()[..] else {
        return None;
    };
    let start = end + 1;
    let stop = start.checked_add(size.parse().ok()?)?;
    let content = rest.get(start..stop)?.to_vec();
    *rest = rest.get(stop + 1..)?;
    Some(content)
}

/// A NUL-terminated list.
fn parse_paths(out: &[u8]) -> Result<Vec<RepoPath>, GitError> {
    out.split(|b| *b == 0)
        .filter(|p| !p.is_empty())
        .map(RepoPath::from_git)
        .collect()
}

fn is_rein_out(path: &RepoPath) -> bool {
    path.as_bytes() == REIN_OUT_DIR || path.starts_with_dir(REIN_OUT_DIR)
}

impl Git {
    pub fn discover(start: &Path) -> Result<Git, GitError> {
        Git::find(start, &[])
    }

    /// For a hook: git describes its own repository in variables there, and
    /// every git command below would obey them, also those of a test that
    /// works in a repository of its own.
    pub fn discover_in_hook(start: &Path) -> Result<Git, GitError> {
        // Without them the folder decides, and that may be another one.
        let git_dir = |env_remove| -> Result<PathBuf, GitError> {
            let args = ["rev-parse", "--absolute-git-dir"];
            let out = output_in(start, env_remove, &args)?;
            if !out.status.success() {
                return Err(command_error(&args, &out));
            }
            let path = RepoPath::from_git(&trim_newline(out.stdout))?.to_fs_path(Path::new(""));
            Ok(path.canonicalize().unwrap_or(path))
        };
        let told = git_dir(&[])?;
        if git_dir(REPOSITORY_ENV).ok().as_ref() != Some(&told) {
            return Err(GitError::Elsewhere(told.to_string_lossy().into_owned()));
        }
        Git::find(start, REPOSITORY_ENV)
    }

    fn find(start: &Path, env_remove: &'static [&'static str]) -> Result<Git, GitError> {
        let args = ["rev-parse", "--show-toplevel"];
        let out = output_in(start, env_remove, &args)?;
        if !out.status.success() {
            if String::from_utf8_lossy(&out.stderr).contains("not a git repository") {
                return Err(GitError::NotARepo);
            }
            return Err(command_error(&args, &out));
        }
        let root = RepoPath::from_git(&trim_newline(out.stdout))?.to_fs_path(Path::new(""));
        Ok(Git { root, env_remove })
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Variables that programs started for this repository must not inherit.
    pub fn env_remove(&self) -> &'static [&'static str] {
        self.env_remove
    }

    fn output(&self, args: &[&str]) -> Result<Output, GitError> {
        output_in(&self.root, self.env_remove, args)
    }

    fn stdout(&self, args: &[&str]) -> Result<Vec<u8>, GitError> {
        let out = self.output(args)?;
        if out.status.success() {
            Ok(out.stdout)
        } else {
            Err(command_error(args, &out))
        }
    }

    /// Feeds `input` from a second thread: git may write output before it
    /// has read everything, and neither side must wait for the other.
    fn with_stdin(&self, args: &[&str], input: &[u8]) -> Result<Vec<u8>, GitError> {
        let mut child = command(&self.root, self.env_remove, args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(|e| io_error(args, &e))?;
        let stdin = child.stdin.take();
        let (written, out) = std::thread::scope(|scope| {
            let writer = scope.spawn(move || stdin.map_or(Ok(()), |mut s| s.write_all(input)));
            let out = child.wait_with_output();
            (writer.join().expect("writer does not panic"), out)
        });
        let out = out.map_err(|e| io_error(args, &e))?;
        if !out.status.success() {
            return Err(command_error(args, &out));
        }
        written.map_err(|e| io_error(args, &e))?;
        Ok(out.stdout)
    }

    /// Exit 1 means "no such thing" for the commands that use this.
    fn optional(&self, args: &[&str]) -> Result<Option<String>, GitError> {
        let out = self.output(args)?;
        match out.status.code() {
            Some(0) => Ok(Some(text(out.stdout))),
            Some(1) => Ok(None),
            _ => Err(command_error(args, &out)),
        }
    }

    /// Full commit id of `rev`, or `None` if it does not name a commit.
    pub fn rev_parse(&self, rev: &str) -> Result<Option<String>, GitError> {
        if rev.is_empty() || rev.starts_with('-') {
            return Ok(None);
        }
        let spec = format!("{rev}^{{commit}}");
        self.optional(&["rev-parse", "--verify", "--quiet", &spec])
    }

    /// The target of `<remote>/HEAD`, such as `origin/main`.
    fn remote_head(&self, remote: &str) -> Result<Option<String>, GitError> {
        let head = format!("refs/remotes/{remote}/HEAD");
        let target = self.optional(&["symbolic-ref", "--quiet", &head])?;
        let name = target
            .as_deref()
            .and_then(|t| t.strip_prefix("refs/remotes/"));
        Ok(name.map(str::to_string))
    }

    /// `origin/HEAD`'s target, else `main` or `master` of `origin`, which a push
    /// leaves without setting `origin/HEAD`, else the local ones.
    pub fn default_base(&self) -> Result<Option<String>, GitError> {
        let origin = self.remote_head("origin")?;
        let names = ["origin/main", "origin/master", "main", "master"];
        for candidate in origin.as_deref().into_iter().chain(names) {
            if self.rev_parse(candidate)?.is_some() {
                return Ok(Some(candidate.to_string()));
            }
        }
        Ok(None)
    }

    /// What a push to `remote` (a name or a URL) is compared with: a branch
    /// of a remote if there is one, since the local `main` may be the very
    /// thing that is pushed.
    pub fn push_base(&self, remote: &str) -> Result<Option<String>, GitError> {
        let mut candidates = vec![self.remote_head("origin")?];
        // No ref has the name of a URL, and git may refuse to look for it.
        candidates.push(self.remote_head(remote).ok().flatten());
        for remote in [remote, "origin"] {
            candidates.extend(["main", "master"].map(|name| Some(format!("{remote}/{name}"))));
        }
        for candidate in candidates.into_iter().flatten() {
            let of_remote = format!("refs/remotes/{candidate}");
            if self.rev_parse(&of_remote).ok().flatten().is_some() {
                return Ok(Some(candidate));
            }
        }
        self.default_base()
    }

    pub fn merge_base(&self, a: &str, b: &str) -> Result<Option<String>, GitError> {
        self.optional(&["merge-base", a, b])
    }

    pub fn is_shallow(&self) -> Result<bool, GitError> {
        Ok(text(self.stdout(&["rev-parse", "--is-shallow-repository"])?) == "true")
    }

    /// The commits up to `commit` that changed `path`, newest first. A merge
    /// counts as one change: what the merged branch did on its way there was
    /// never the state of this one.
    pub fn commits_changing(&self, commit: &str, path: &str) -> Result<Vec<String>, GitError> {
        let args = ["log", "--first-parent", "--format=%H", commit, "--", path];
        let out = self.stdout(&args)?;
        Ok(text(out).lines().map(str::to_string).collect())
    }

    /// The folder `path` of `commit` as a tree, if there is such a folder.
    pub fn tree(&self, commit: &str, path: &str) -> Result<Option<String>, GitError> {
        let args = ["ls-tree", "-d", "-z", "--full-tree", commit, "--", path];
        let out = self.stdout(&args)?;
        // `<mode> <type> <oid>\t<path>`; a submodule is a commit, no tree.
        let entry = String::from_utf8_lossy(&out);
        let tree = entry.split_once('\t').and_then(|(entry, _)| {
            let [_, "tree", id] = entry.split(' ').collect::<Vec<_>>()[..] else {
                return None;
            };
            Some(id.to_string())
        });
        Ok(tree)
    }

    /// Where git keeps `name`, such as `objects`; linked worktrees share it.
    pub fn git_path(&self, name: &str) -> Result<PathBuf, GitError> {
        let path = trim_newline(self.stdout(&["rev-parse", "--git-path", name])?);
        Ok(RepoPath::from_git(&path)?.to_fs_path(&self.root))
    }

    /// The git folder that all worktrees share.
    pub fn common_dir(&self) -> Result<PathBuf, GitError> {
        let path = trim_newline(self.stdout(&["rev-parse", "--git-common-dir"])?);
        Ok(RepoPath::from_git(&path)?.to_fs_path(&self.root))
    }

    /// The hash that names objects: `sha1` or `sha256`.
    pub fn object_format(&self) -> Result<String, GitError> {
        Ok(text(self.stdout(&["rev-parse", "--show-object-format"])?))
    }

    /// Whether git would leave out an untracked file at `path`.
    pub fn is_ignored(&self, path: &str) -> Result<bool, GitError> {
        let args = ["check-ignore", "-q", "--", path];
        let out = self.output(&args)?;
        match out.status.code() {
            Some(0) => Ok(true),
            Some(1) => Ok(false),
            _ => Err(command_error(&args, &out)),
        }
    }

    /// The same for a path of git, whatever its bytes.
    pub fn is_ignored_path(&self, path: &RepoPath) -> Result<bool, GitError> {
        // `check-ignore` ends in 1 without a match, which is no error here.
        let args = [
            "ls-files",
            "--others",
            "--ignored",
            "--exclude-standard",
            "-z",
        ];
        let args = [&["--literal-pathspecs"], &args[..], &["--"]].concat();
        let out = command(&self.root, self.env_remove, &args)
            .arg(path.to_fs_path(Path::new("")))
            .output()
            .map_err(|e| io_error(&args, &e))?;
        if out.status.success() {
            Ok(!out.stdout.is_empty())
        } else {
            Err(command_error(&args, &out))
        }
    }

    /// Whether .gitignore names `path`, tracked or not.
    pub fn has_ignore_rule(&self, path: &str) -> Result<bool, GitError> {
        let args = ["check-ignore", "-q", "--no-index", "--", path];
        Ok(self.optional(&args)?.is_some())
    }

    /// Where git looks for hooks instead of in the repository.
    pub fn hooks_path(&self) -> Result<Option<String>, GitError> {
        self.optional(&["config", "--type=path", "--get", "core.hooksPath"])
    }

    pub fn head(&self) -> Result<String, GitError> {
        Ok(text(self.stdout(&["rev-parse", "HEAD"])?))
    }

    /// Everything that differs between `merge_base` and the working tree:
    /// committed, staged, unstaged, deleted and untracked (not ignored).
    pub fn worktree_changes(&self, merge_base: &str) -> Result<Vec<Change>, GitError> {
        let diff = self.stdout(&[
            "diff",
            "--name-status",
            "-z",
            "--no-renames",
            "--no-ext-diff",
            "--no-textconv",
            ALL_SUBMODULES,
            merge_base,
            "--",
        ])?;
        let mut changes = Vec::new();
        let mut fields = diff.split(|b| *b == 0).filter(|f| !f.is_empty());
        while let (Some(status), Some(path)) = (fields.next(), fields.next()) {
            let kind = match status[0] {
                b'A' => ChangeKind::Added,
                b'D' => ChangeKind::Deleted,
                b'T' => ChangeKind::TypeChanged,
                _ => ChangeKind::Modified,
            };
            changes.push(Change {
                path: RepoPath::from_git(path)?,
                kind,
            });
        }
        for path in self.untracked()? {
            let kind = ChangeKind::Untracked;
            changes.push(Change { path, kind });
        }
        // Stable sort: a path removed from the index but still on disk is
        // both Deleted and Untracked; keep the diff entry.
        changes.sort_by(|a, b| a.path.cmp(&b.path));
        changes.dedup_by(|a, b| a.path == b.path);
        Ok(changes)
    }

    /// Files git neither tracks nor ignores.
    fn untracked(&self) -> Result<Vec<RepoPath>, GitError> {
        let out = self.stdout(&["ls-files", "--others", "--exclude-standard", "-z"])?;
        let mut paths = parse_paths(&out)?;
        // Only rein's own output: what someone committed there counts.
        paths.retain(|p| !is_rein_out(p));
        Ok(paths)
    }

    /// Every file of the working tree that git knows of or would add, sorted.
    /// What a sparse checkout leaves out belongs to it all the same.
    pub fn worktree_files(&self) -> Result<Vec<RepoPath>, GitError> {
        let mut paths = self.untracked()?;
        for entry in self.stdout(&["ls-files", "-v", "-z"])?.split(|b| *b == 0) {
            let [tag, b' ', path @ ..] = entry else {
                continue;
            };
            let path = RepoPath::from_git(path)?;
            if *tag == b'S' || path.to_fs_path(&self.root).symlink_metadata().is_ok() {
                paths.push(path);
            }
        }
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    /// The `changes` (relative to `merge_base`) that the base tip does not
    /// have yet. The others were merged (squashed) from this very branch.
    pub fn unmerged<'a>(
        &self,
        base_sha: &str,
        merge_base: &str,
        changes: &'a [Change],
    ) -> Result<Vec<&'a Change>, GitError> {
        if base_sha == merge_base || changes.is_empty() {
            return Ok(changes.iter().collect());
        }
        let from_base = self.worktree_changes(base_sha)?;
        let from_base: BTreeSet<&RepoPath> = from_base.iter().map(|c| &c.path).collect();
        let is_open = |c: &&Change| from_base.contains(&c.path);
        Ok(changes.iter().filter(is_open).collect())
    }

    /// What the base branch changed since `merge_base` and the working tree
    /// does not have.
    pub fn missing_from_worktree(
        &self,
        base_sha: &str,
        merge_base: &str,
    ) -> Result<Vec<RepoPath>, GitError> {
        if base_sha == merge_base {
            return Ok(vec![]);
        }
        let args = ["diff-tree", "-r", "-z", "--name-only", "--no-renames"];
        let changed = self.stdout(&[&args[..], &[merge_base, base_sha, "--"]].concat())?;
        let changed: BTreeSet<RepoPath> = parse_paths(&changed)?.into_iter().collect();
        let differing = self.worktree_changes(base_sha)?.into_iter().map(|c| c.path);
        Ok(differing.filter(|p| changed.contains(p)).collect())
    }

    /// Paths that make the worktree differ from HEAD (rein's output excluded).
    pub fn dirty_paths(&self) -> Result<Vec<RepoPath>, GitError> {
        // `all`, not `normal`: with `normal` an ignored-by-us `.rein/out/`
        // would collapse into a dirty-looking `.rein/` entry.
        let out = self.stdout(&[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            ALL_SUBMODULES,
        ])?;
        let mut paths = Vec::new();
        for entry in out.split(|b| *b == 0).filter(|e| e.len() > 3) {
            let path = RepoPath::from_git(&entry[3..])?;
            if !is_rein_out(&path) {
                paths.push(path);
            }
        }
        paths.sort();
        Ok(paths)
    }

    /// Tracked files whose edits git was told not to report
    /// (`assume-unchanged`, `skip-worktree`). Files left out by a sparse
    /// checkout are not on disk and do not count.
    pub fn hidden_paths(&self) -> Result<Vec<RepoPath>, GitError> {
        let sparse = ["config", "--type=bool", "--get", "core.sparseCheckout"];
        let sparse = self.optional(&sparse)?.as_deref() == Some("true");
        let mut hidden = Vec::new();
        for entry in self.stdout(&["ls-files", "-v", "-z"])?.split(|b| *b == 0) {
            let [tag, b' ', path @ ..] = entry else {
                continue;
            };
            let path = RepoPath::from_git(path)?;
            let is_hidden = match tag {
                b'S' => !sparse || path.to_fs_path(&self.root).symlink_metadata().is_ok(),
                tag => tag.is_ascii_lowercase(),
            };
            if is_hidden {
                hidden.push(path);
            }
        }
        Ok(hidden)
    }

    /// Files below `dir` in `commit`; empty if there is no such folder.
    pub fn list_files(&self, commit: &str, dir: &str) -> Result<Vec<RepoPath>, GitError> {
        let dir = format!("{dir}/");
        let args = ["ls-tree", "-r", "-z", "--name-only", "--full-tree", commit];
        parse_paths(&self.stdout(&[&args[..], &["--", &dir]].concat())?)
    }

    /// Links and submodules at or below `paths` in `commit`.
    pub fn irregular_files(&self, commit: &str, paths: &[&str]) -> Result<Vec<RepoPath>, GitError> {
        let args = ["ls-tree", "-r", "-z", "--full-tree", commit, "--"];
        let out = self.stdout(&[&args[..], paths].concat())?;
        let mut irregular = vec![];
        // `<mode> <type> <oid>\t<path>`
        for entry in out.split(|b| *b == 0).filter(|e| !e.starts_with(b"100")) {
            if let Some(tab) = entry.iter().position(|b| *b == b'\t') {
                irregular.push(RepoPath::from_git(&entry[tab + 1..])?);
            }
        }
        Ok(irregular)
    }

    /// `None` if `commit` has nothing at `path`; an error if what it has is
    /// not a regular file, such as a symbolic link.
    pub fn read_optional(&self, commit: &str, path: &str) -> Result<Option<Vec<u8>>, GitError> {
        let args = ["ls-tree", "-z", "--full-tree", commit, "--", path];
        let entry = self.stdout(&args)?;
        if entry.is_empty() {
            return Ok(None);
        }
        // `<mode> <type> <oid>\t<path>`
        if !entry.starts_with(b"100") {
            return Err(GitError::Command {
                command: args.join(" "),
                stderr: format!("{path} is not a regular file"),
            });
        }
        let path = RepoPath::from_git(path.as_bytes())?;
        Ok(self.read_files(commit, &[path])?.pop())
    }

    /// Contents of `paths` in `commit`, in the same order. One git process
    /// reads them all: starting one per file is slow on Windows.
    pub fn read_files(&self, commit: &str, paths: &[RepoPath]) -> Result<Vec<Vec<u8>>, GitError> {
        let args = ["cat-file", "--batch"];
        let failed = |why: String| GitError::Command {
            command: args.join(" "),
            stderr: why,
        };
        if paths.is_empty() {
            return Ok(vec![]);
        }
        let mut request = Vec::new();
        for path in paths {
            if path.as_bytes().contains(&b'\n') {
                return Err(failed(format!("line break in path {}", path.display())));
            }
            request.extend_from_slice(commit.as_bytes());
            request.push(b':');
            request.extend_from_slice(path.as_bytes());
            request.push(b'\n');
        }
        let out = self.with_stdin(&args, &request)?;
        let mut rest = &out[..];
        let mut contents = Vec::with_capacity(paths.len());
        for path in paths {
            let content = next_blob(&mut rest)
                .ok_or_else(|| failed(format!("cannot read {} in {commit}", path.display())))?;
            contents.push(content);
        }
        Ok(contents)
    }

    /// Values of the trailer `key` in the commits `range_start..HEAD`,
    /// sorted, without blanks and repeats.
    pub fn trailers(&self, range_start: &str, key: &str) -> Result<Vec<String>, GitError> {
        // Local settings must not decide what counts as a trailer.
        let format = format!("--format=%(trailers:key={key},valueonly,separator=%x00)%x00");
        let range = format!("{range_start}..HEAD");
        let args = ["-c", "trailer.separators=:", "log", "--no-show-signature"];
        let out = self.stdout(&[&args[..], &[&format, &range, "--"]].concat())?;
        let values: BTreeSet<String> = out
            .split(|b| *b == 0)
            .map(|v| String::from_utf8_lossy(v).trim().to_string())
            .filter(|v| !v.is_empty())
            .collect();
        Ok(values.into_iter().collect())
    }

    /// The first of `paths` (relative to the root) that git tracks.
    pub fn first_tracked(&self, paths: &[PathBuf]) -> Result<Option<RepoPath>, GitError> {
        // In chunks: the length of a command line is limited.
        for chunk in paths.chunks(100) {
            let args = ["--literal-pathspecs", "ls-files", "-z", "--"];
            let out = command(&self.root, self.env_remove, &args)
                .args(chunk)
                .output()
                .map_err(|e| io_error(&args, &e))?;
            if !out.status.success() {
                return Err(command_error(&args, &out));
            }
            if let Some(path) = out.stdout.split(|b| *b == 0).find(|p| !p.is_empty()) {
                return RepoPath::from_git(path).map(Some);
            }
        }
        Ok(None)
    }

    /// Reference only: `git patch-id` ignores whitespace, so it is never
    /// evidence for a verdict.
    pub fn patch_id(&self, merge_base: &str) -> Result<Option<String>, GitError> {
        let args = ["diff", "--no-ext-diff", "--no-textconv", ALL_SUBMODULES];
        let diff = self.stdout(&[&args[..], &[merge_base, "--"]].concat())?;
        if diff.is_empty() {
            return Ok(None);
        }
        let out = self.with_stdin(&["patch-id", "--stable"], &diff)?;
        Ok(text(out).split_whitespace().next().map(str::to_string))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_that_git_tells_a_hook_is_left_out() {
        let out = Command::new("git")
            .args(["rev-parse", "--local-env-vars"])
            .output()
            .unwrap();
        let named = String::from_utf8(out.stdout).unwrap();
        assert!(named.lines().count() > 5, "{named}");
        for name in named.lines() {
            assert!(REPOSITORY_ENV.contains(&name), "{name}");
        }
    }
}
