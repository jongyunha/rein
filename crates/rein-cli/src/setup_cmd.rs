//! `rein setup` and the hook that it installs.

use std::io::{IsTerminal, Read};
use std::path::Path;

use rein_core::git::{Git, GitError};
use rein_core::hook::{Pushed, install, pushed};
use rein_core::outcome::Finding;
use rein_core::policy::worktree_policy;
use rein_core::process::{other_program, resolve_program};

use crate::catalog::Catalog;
use crate::cli::{Format, TOOL_ERROR};
use crate::contract_cmd::finish;
use crate::render::{params, printable, render_error};

pub(crate) fn setup(format: Format, cat: &Catalog) -> i32 {
    finish(run(format, cat).map_err(|finding| render_error(&finding, cat)))
}

fn run(format: Format, cat: &Catalog) -> Result<String, Finding> {
    let git = Git::discover(Path::new(".")).map_err(|e| e.to_finding())?;
    // Without a policy every push would end in an error.
    worktree_policy(&git)?;
    let (path, created) = install(&git)?;
    let path = path.to_string_lossy();
    let path_env = std::env::var_os("PATH");
    let is_on_path = resolve_program("rein", git.root(), path_env.as_deref()).is_some();
    let other = other_program("rein", git.root(), path_env.as_deref());
    let other = other.map(|path| path.to_string_lossy().into_owned());
    if format == Format::Json {
        let shown = serde_json::json!({
            "hook": path,
            "created": created,
            "is_on_path": is_on_path,
            "other_on_path": other,
        });
        return Ok(format!("{shown:#}\n"));
    }
    let key = if created {
        "setup-created"
    } else {
        "setup-kept"
    };
    let mut out = cat.render(key, &params(&[("path", &path)])) + "\n";
    if !is_on_path {
        out += &(cat.render("setup-not-on-path", &params(&[])) + "\n");
    }
    if let Some(path) = other {
        out += &(cat.render("setup-other-on-path", &params(&[("path", &path)])) + "\n");
    }
    Ok(printable(out))
}

/// `verify` judges HEAD against a base, as the hook of a repository.
/// `only_head`: another hook may need what git says on stdin.
pub(crate) fn pre_push(
    remote: &str,
    only_head: bool,
    verify: impl FnOnce(Option<String>) -> i32,
    cat: &Catalog,
) -> i32 {
    let (refs, base) = match look(remote, only_head) {
        Ok(found) => found,
        Err(e) => {
            eprint!("{}", render_error(&e.to_finding(), cat));
            return TOOL_ERROR;
        }
    };
    let say = |key: &str, values: &[(&str, &str)]| {
        eprintln!("{}", printable(cat.render(key, &params(values))));
    };
    let name = |r: &Pushed| match r {
        Pushed::Other(name) => Some(name.clone()),
        _ => None,
    };
    let others: Vec<String> = refs.iter().filter_map(name).collect();
    if !others.is_empty() {
        say("hook-not-judged", &[("refs", &others.join(", "))]);
    }
    if only_head {
        say("hook-only-head", &[]);
    } else if !refs.contains(&Pushed::Head) {
        return 0;
    }
    if base.has_head {
        say("hook-nothing-to-compare", &[]);
    }
    verify(base.name)
}

struct Base {
    name: Option<String>,
    /// Then there is no difference that could break a rule.
    has_head: bool,
}

fn look(remote: &str, only_head: bool) -> Result<(Vec<Pushed>, Base), GitError> {
    let git = Git::discover_in_hook(Path::new("."))?;
    let head = git.rev_parse("HEAD")?;
    let mut told = vec![];
    if !only_head && !std::io::stdin().is_terminal() {
        // A line that cannot be read counts as HEAD.
        let _ = std::io::stdin().read_to_end(&mut told);
    }
    let is_head = |oid: &str| head.is_some() && git.rev_parse(oid).ok() == Some(head.clone());
    let refs = pushed(&String::from_utf8_lossy(&told), is_head);
    let name = git.push_base(remote)?;
    let has_head = match (&name, &head) {
        // What a remote has already was judged on its way there.
        (Some(base), Some(head)) if ["main", "master"].contains(&base.as_str()) => {
            git.merge_base(base, head)?.as_ref() == Some(head)
        }
        _ => false,
    };
    Ok((refs, Base { name, has_head }))
}
