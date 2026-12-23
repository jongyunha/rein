//! `rein contract new` and `rein contract status`.

use std::io::ErrorKind;
use std::path::Path;

use rein_core::contract::{CONTRACTS_DIR, is_contract_id};
use rein_core::git::Git;
use rein_core::outcome::Finding;
use rein_core::rules;
use rein_core::status::{StatusReport, contract_status, next_criterion_id};

use crate::catalog::Catalog;
use crate::cli::{Format, TOOL_ERROR, print_out, rein_version};
use crate::render::{params, render_error, render_status};

/// Finishes a command that is not a verdict: 0, or 2 with the reason on
/// stderr so that stdout stays empty or JSON.
pub(crate) fn finish(result: Result<String, String>) -> i32 {
    match result {
        Ok(text) => {
            print_out(&text);
            0
        }
        Err(problem) => {
            eprint!("{problem}");
            TOOL_ERROR
        }
    }
}

pub(crate) fn new(id: &str, chore: bool, format: Format, cat: &Catalog) -> i32 {
    let created = create(id, chore, cat);
    finish(created.map(|files| match format {
        Format::Human => {
            let lines = files.map(|f| format!("{f}\n")).concat();
            lines + &cat.render("contract-created", &params(&[("contract", id)])) + "\n"
        }
        Format::Json => {
            format!("{:#}\n", serde_json::json!({"id": id, "files": files}))
        }
    }))
}

/// Returns the created files, relative to the repository root.
fn create(id: &str, chore: bool, cat: &Catalog) -> Result<[String; 2], String> {
    let refuse = |key: &str| {
        let finding = Finding::new(&rules::ARG_CONTRACT, key).param("contract", id);
        render_error(&finding, cat)
    };
    let git = Git::discover(Path::new(".")).map_err(|e| render_error(&e.to_finding(), cat))?;
    if !is_contract_id(id) {
        return Err(refuse("arg-contract-id"));
    }
    let criterion = next_criterion_id(git.root());
    let folder = format!("{CONTRACTS_DIR}/{id}");
    let failed = |path: &str, e: std::io::Error| {
        let values = params(&[("path", path), ("detail", &e.to_string())]);
        cat.render("contract-write-failed", &values) + "\n"
    };
    std::fs::create_dir_all(git.root().join(CONTRACTS_DIR))
        .map_err(|e| failed(CONTRACTS_DIR, e))?;
    // Fails if the folder exists, whatever is in it.
    std::fs::create_dir(git.root().join(&folder)).map_err(|e| match e.kind() {
        ErrorKind::AlreadyExists => refuse("arg-contract-exists"),
        _ => failed(&folder, e),
    })?;
    let spec = cat.render("contract-spec-template", &params(&[("contract", id)])) + "\n";
    let files = ["acceptance.toml", "spec.md"].map(|name| format!("{folder}/{name}"));
    for (path, text) in files.iter().zip([acceptance(id, chore, &criterion), spec]) {
        std::fs::write(git.root().join(path), text).map_err(|e| failed(path, e))?;
    }
    Ok(files)
}

/// Not valid until `covers` and `text` are filled in, so an untouched
/// template never links anything.
fn acceptance(id: &str, chore: bool, criterion: &str) -> String {
    let kind = if chore {
        "kind = \"chore\"     # feature | chore"
    } else {
        "kind = \"feature\"   # feature | chore"
    };
    let mut text = format!(
        "{kind}\n\
         status = \"active\"  # active | closed\n\
         covers = []        # e.g. \"src/auth/**\", \"tests/auth/**\"\n"
    );
    if !chore {
        text += &format!(
            "\n[[criterion]]\n\
             id = \"{criterion}\"      # test name: {id}::{criterion}\n\
             kind = \"ensures\"   # requires | ensures | invariant\n\
             text = \"\"\n\
             verify = \"test\"    # test | manual\n"
        );
    }
    text
}

pub(crate) fn status(
    base: Option<&str>,
    contracts: &[String],
    format: Format,
    cat: &Catalog,
) -> i32 {
    let report = contract_status(Path::new("."), base, contracts, &rein_version());
    finish(match report {
        Ok(report) => Ok(show(&report, format, cat)),
        Err(finding) => Err(render_error(&finding, cat)),
    })
}

fn show(report: &StatusReport, format: Format, cat: &Catalog) -> String {
    match format {
        Format::Human => render_status(report, cat),
        Format::Json => serde_json::to_string_pretty(report).expect("report serializes") + "\n",
    }
}
