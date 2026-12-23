//! Snapshot of what is judged: the change set and a content hash over it.
//!
//! Both modes hash the working tree. Commit mode requires a clean tree at
//! the start, so there the two are identical; re-taking the snapshot at the
//! end then also catches tracked or new files that a check modified.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{ErrorKind, Read};
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::git::{Change, ChangeKind, Git, GitError, RepoPath};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Worktree,
    Commit,
}

/// `CI` set to anything but empty, `false` or `0` means commit mode.
pub fn default_mode(ci_env: Option<&str>) -> Mode {
    match ci_env {
        None | Some("" | "false" | "0") => Mode::Worktree,
        Some(_) => Mode::Commit,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    File,
    Exec,
    Symlink,
    Deleted,
    /// A directory where git reports one path: a submodule or nested repo.
    Gitlink,
}

impl EntryKind {
    fn tag(self) -> u8 {
        match self {
            EntryKind::File => b'f',
            EntryKind::Exec => b'x',
            EntryKind::Symlink => b'l',
            EntryKind::Deleted => b'd',
            EntryKind::Gitlink => b'g',
        }
    }
}

pub type Entry = (EntryKind, [u8; 32]);

#[derive(Clone, Debug)]
pub struct Snapshot {
    pub merge_base: String,
    pub changes: Vec<Change>,
    pub entries: BTreeMap<RepoPath, Entry>,
    /// `sha256:<hex>` over the sorted entries.
    pub content_hash: String,
}

#[derive(Debug, thiserror::Error)]
pub enum SnapshotError {
    #[error(transparent)]
    Git(#[from] GitError),
    #[error("cannot read {path}: {error}")]
    Io { path: String, error: String },
}

pub fn take_snapshot(git: &Git, merge_base: &str) -> Result<Snapshot, SnapshotError> {
    let changes = git.worktree_changes(merge_base)?;
    let mut entries = BTreeMap::new();
    for change in &changes {
        // The change took it out of git and tells git to ignore it, such as
        // the results of a check: a file there now is not part of the change.
        let is_gone = change.kind == ChangeKind::Deleted && git.is_ignored_path(&change.path)?;
        let entry = if is_gone {
            deleted()
        } else {
            read_entry(&change.path.to_fs_path(git.root())).map_err(|e| SnapshotError::Io {
                path: change.path.display(),
                error: e.to_string(),
            })?
        };
        entries.insert(change.path.clone(), entry);
    }
    Ok(Snapshot {
        merge_base: merge_base.to_string(),
        changes,
        content_hash: hash_entries(&entries),
        entries,
    })
}

/// Paths whose entry differs or exists on one side only, in byte order.
pub fn changed_between(a: &Snapshot, b: &Snapshot) -> Vec<RepoPath> {
    let paths: BTreeSet<&RepoPath> = a.entries.keys().chain(b.entries.keys()).collect();
    paths
        .into_iter()
        .filter(|p| a.entries.get(*p) != b.entries.get(*p))
        .cloned()
        .collect()
}

/// Per entry: path, NUL, kind tag, NUL, hex(sha256(content)), LF.
fn hash_entries(entries: &BTreeMap<RepoPath, Entry>) -> String {
    let mut hasher = Sha256::new();
    for (path, (kind, digest)) in entries {
        hasher.update(path.as_bytes());
        hasher.update([0, kind.tag(), 0]);
        hasher.update(hex::encode(digest));
        hasher.update(b"\n");
    }
    format!("sha256:{}", hex::encode(hasher.finalize()))
}

fn deleted() -> Entry {
    (EntryKind::Deleted, Sha256::digest(b"").into())
}

fn read_entry(path: &Path) -> std::io::Result<Entry> {
    let empty: [u8; 32] = Sha256::digest(b"").into();
    let meta = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta,
        Err(e) if matches!(e.kind(), ErrorKind::NotFound | ErrorKind::NotADirectory) => {
            return Ok(deleted());
        }
        Err(e) => return Err(e),
    };
    if meta.is_symlink() {
        let target = std::fs::read_link(path)?;
        let digest = Sha256::digest(target.as_os_str().as_encoded_bytes());
        return Ok((EntryKind::Symlink, digest.into()));
    }
    if meta.is_dir() {
        return Ok((EntryKind::Gitlink, empty));
    }
    let kind = if is_executable(&meta) {
        EntryKind::Exec
    } else {
        EntryKind::File
    };
    Ok((kind, hash_file(path)?))
}

fn hash_file(path: &Path) -> std::io::Result<[u8; 32]> {
    let mut file = std::fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            return Ok(hasher.finalize().into());
        }
        hasher.update(&buf[..n]);
    }
}

#[cfg(unix)]
fn is_executable(meta: &std::fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_meta: &std::fs::Metadata) -> bool {
    false
}
