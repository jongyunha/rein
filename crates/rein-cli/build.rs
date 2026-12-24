//! Tells the program which commit it is built from.

use std::path::{Path, PathBuf};
use std::process::Command;

/// What ends up in the program.
const SOURCES: [&str; 8] = [
    "Cargo.lock",
    "Cargo.toml",
    "crates/rein-cli/build.rs",
    "crates/rein-cli/src",
    "crates/rein-core/src",
    "i18n",
    "schemas",
    "templates",
];

fn main() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for path in SOURCES {
        println!("cargo::rerun-if-changed={}", root.join(path).display());
    }
    let version = env!("CARGO_PKG_VERSION");
    let build = match commit(&root) {
        Some(commit) => format!("{version}+{commit}"),
        None => version.to_string(),
    };
    println!("cargo::rustc-env=REIN_BUILD={build}");
}

/// `None` if the source is not a checkout of its own: a wrong commit would be
/// worse than none.
fn commit(root: &Path) -> Option<String> {
    let top = PathBuf::from(git(root, &["rev-parse", "--show-toplevel"])?);
    if top.canonicalize().ok()? != root.canonicalize().ok()? {
        return None;
    }
    for name in ["HEAD", "logs/HEAD"] {
        let path = root.join(git(root, &["rev-parse", "--git-path", name])?);
        // Cargo would build again every time for a file that is not there.
        if path.exists() {
            println!("cargo::rerun-if-changed={}", path.display());
        }
    }
    let head = git(root, &["rev-parse", "HEAD"])?;
    let changed = git(
        root,
        &[&["status", "--porcelain", "--"], &SOURCES[..]].concat(),
    )?;
    let dirty = if changed.is_empty() { "" } else { "-dirty" };
    Some(format!("{}{dirty}", head.get(..7)?))
}

fn git(root: &Path, args: &[&str]) -> Option<String> {
    let mut command = Command::new("git");
    command.arg("-C").arg(root).args(args);
    // A hook that builds has variables that name its own repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE", "GIT_PREFIX"] {
        command.env_remove(name);
    }
    let out = command.output().ok().filter(|out| out.status.success())?;
    Some(String::from_utf8(out.stdout).ok()?.trim().to_string())
}
