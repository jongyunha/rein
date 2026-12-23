//! Whether a tag may become a release.

use std::io::{Error, ErrorKind, Result};
use std::path::Path;
use std::process::Command;

use crate::docs;

/// All that speaks against it. An error where that cannot be told.
pub fn check(root: &Path, tag: &str) -> Result<Vec<String>> {
    let version = value(root, "Cargo.toml", &["workspace", "package", "version"])?;
    let wanted = value(root, "rein.toml", &["rein"])?;
    let mut problems = vec![];
    if tag != format!("v{version}") {
        problems.push(format!(
            "the tag is {tag:?}, and Cargo.toml asks for v{version}"
        ));
    }
    if wanted != format!("={version}") {
        problems.push(format!(
            "rein.toml has rein = {wanted:?}, and not \"={version}\""
        ));
    }
    let behind = docs::check(root)?;
    problems.extend(behind.iter().map(ToString::to_string));
    if !is_on_main(root)? {
        problems.push("this commit is not on origin/main".to_string());
    }
    Ok(problems)
}

fn value(root: &Path, file: &str, keys: &[&str]) -> Result<String> {
    let text = std::fs::read_to_string(root.join(file))?;
    let invalid = |detail: String| Error::new(ErrorKind::InvalidData, format!("{file}: {detail}"));
    let table: toml::Table = text.parse().map_err(|e| invalid(format!("{e}")))?;
    let value = toml::Value::Table(table);
    let found = keys.iter().try_fold(&value, |value, key| value.get(key));
    let found = found.and_then(toml::Value::as_str);
    let found = found.ok_or_else(|| invalid(format!("no {}", keys.join("."))))?;
    Ok(found.to_string())
}

fn is_on_main(root: &Path) -> Result<bool> {
    let mut git = Command::new("git");
    // A hook hands its repository down.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        git.env_remove(name);
    }
    git.current_dir(root)
        .args(["merge-base", "--is-ancestor", "HEAD", "origin/main"]);
    let out = git.output()?;
    match out.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(Error::other(format!(
            "git merge-base: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        ))),
    }
}
