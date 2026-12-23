//! The pre-push hook: a verdict before others see the commits. It is a
//! convenience, since `--no-verify` skips it; the verdict that counts is the
//! one of the server.

use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

use crate::git::{Git, GitError};
use crate::outcome::Finding;
use crate::process::is_executable;
use crate::rules;

const SCRIPT: &str = "#!/bin/sh\nexec rein hook pre-push \"$@\"  # rein setup\n";
const CALL: &str = "rein hook pre-push";
/// For a hook that is not ours. Others may read there what git says about
/// the push, as git-lfs does, so with `--head` rein does not touch it.
pub const LINE: &str = "rein hook pre-push --head \"$@\" || exit 1";

/// One ref of a push.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Pushed {
    /// The commit that is checked out, whatever the ref is called.
    Head,
    /// Something else, by its local name: a verdict on HEAD says nothing
    /// about it.
    Other(String),
    Deleted,
}

/// Reads what git writes to the hook, one line per ref:
/// `<local ref> <local oid> <remote ref> <remote oid>`. The object of an
/// annotated tag is not the commit, so `is_head` has to look behind it.
pub fn pushed(stdin: &str, is_head: impl Fn(&str) -> bool) -> Vec<Pushed> {
    let lines = stdin.lines().filter(|line| !line.trim().is_empty());
    lines
        .map(|line| {
            // From the right: a local name such as `:/fix this` has spaces.
            let fields: Vec<&str> = line.rsplitn(4, ' ').collect();
            let [_, _, oid, name] = fields[..] else {
                // Unknown, so rather one verdict too many.
                return Pushed::Head;
            };
            if oid.bytes().all(|b| b == b'0') {
                Pushed::Deleted
            } else if is_head(oid) {
                Pushed::Head
            } else {
                Pushed::Other(name.to_string())
            }
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Installed {
    /// git runs a hook that calls rein.
    Yes(PathBuf),
    /// There is no hook, or git does not run the one of rein.
    No(PathBuf),
    /// It would call rein, but git does not run it.
    Disabled(PathBuf),
    /// An empty `core.hooksPath`: git runs no hook at all.
    Off,
    /// Another hook or a hook manager is in charge, and whether it calls
    /// rein cannot be seen from here.
    Other(PathBuf),
}

pub fn installed(git: &Git) -> Result<Installed, GitError> {
    let hooks_path = git.hooks_path()?;
    if hooks_path.as_deref() == Some("") {
        return Ok(Installed::Off);
    }
    let path = git.git_path("hooks/pre-push")?;
    let text = std::fs::read(&path).unwrap_or_default();
    let text = String::from_utf8_lossy(&text);
    let is_call = |line: &str| line.contains(CALL) && !line.trim_start().starts_with('#');
    let calls_rein = text.lines().any(is_call);
    // Other repositories may use the same folder.
    let is_link = |folder: &Path| folder.is_symlink();
    Ok(if calls_rein && is_executable(&path) {
        Installed::Yes(path)
    } else if calls_rein && text != SCRIPT {
        Installed::Disabled(path)
    } else if (hooks_path.is_some() && !is_own_folder(git, &path)?)
        || path.parent().is_some_and(is_link)
    {
        Installed::Other(path)
    } else if path.symlink_metadata().is_err() || text == SCRIPT {
        Installed::No(path)
    } else {
        Installed::Other(path)
    })
}

/// Some tools set `core.hooksPath` to what it is without them.
fn is_own_folder(git: &Git, hook: &Path) -> Result<bool, GitError> {
    let own = git.common_dir()?.join("hooks");
    let real = |path: &Path| path.canonicalize().ok();
    // Neither may be there yet, but the folder of both is.
    let same = |a: &Path, b: &Path| {
        a.file_name() == b.file_name() && {
            let parents = (a.parent().and_then(real), b.parent().and_then(real));
            parents.0.is_some() && parents.0 == parents.1
        }
    };
    Ok(hook.parent().is_some_and(|folder| same(folder, &own)))
}

/// Creates the hook unless rein is called already. Says where the hook is,
/// and whether this changed something.
pub fn install(git: &Git) -> Result<(PathBuf, bool), Finding> {
    let path = match installed(git).map_err(|e| e.to_finding())? {
        Installed::Yes(path) => return Ok((path, false)),
        Installed::No(path) => path,
        Installed::Off => return Err(Finding::new(&rules::ARG_START, "start-hooks-off")),
        Installed::Disabled(path) => {
            return Err(Finding::new(&rules::ARG_START, "start-hook-disabled")
                .param("path", path.to_string_lossy()));
        }
        Installed::Other(path) => {
            return Err(Finding::new(&rules::ARG_START, "start-hook-foreign")
                .param("path", path.to_string_lossy())
                .param("line", LINE));
        }
    };
    if git.default_base().map_err(|e| e.to_finding())?.is_none() {
        return Err(Finding::new(&rules::ARG_START, "start-hook-no-base"));
    }
    create(&path).map_err(|e| {
        Finding::new(&rules::ARG_START, "start-unwritable")
            .param("path", path.to_string_lossy())
            .param("detail", e.to_string())
    })?;
    Ok((path, true))
}

fn create(path: &Path) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        std::fs::create_dir_all(folder)?;
    }
    match OpenOptions::new().write(true).create_new(true).open(path) {
        Ok(mut file) => file.write_all(SCRIPT.as_bytes())?,
        // Ours, but git does not run it.
        Err(e)
            if e.kind() == ErrorKind::AlreadyExists
                && std::fs::read(path)? == SCRIPT.as_bytes() => {}
        Err(e) => return Err(e),
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, PermissionsExt::from_mode(0o755))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "1111111111111111111111111111111111111111";
    const ELSE: &str = "2222222222222222222222222222222222222222";
    const ZERO: &str = "0000000000000000000000000000000000000000";

    #[test]
    fn every_ref_is_told_apart() {
        let stdin = format!(
            "refs/heads/work {HEAD} refs/heads/other-name {ZERO}\n\
             refs/heads/other {ELSE} refs/heads/other {HEAD}\n\
             (delete) {ZERO} refs/heads/old {HEAD}\n\
             :/fix this {ELSE} refs/heads/fix {ZERO}\n"
        );
        let expected = [
            Pushed::Head,
            Pushed::Other("refs/heads/other".into()),
            Pushed::Deleted,
            Pushed::Other(":/fix this".into()),
        ];
        assert_eq!(pushed(&stdin, |oid| oid == HEAD), expected);
    }

    #[test]
    fn what_cannot_be_read_is_judged() {
        assert_eq!(pushed("refs/heads/work\n", |_| false), [Pushed::Head]);
        assert_eq!(pushed("\n", |_| true), []);
    }
}
