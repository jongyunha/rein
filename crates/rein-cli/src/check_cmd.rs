//! `rein check self`.

use std::path::Path;

use rein_core::outcome::combine_all;
use rein_core::self_check::check_self;

use crate::catalog::Catalog;
use crate::cli::{Format, print_out, rein_version};
use crate::render::{params, render_error};

pub(crate) fn self_check(format: Format, ci: bool, cat: &Catalog) -> i32 {
    let findings = check_self(Path::new("."), &rein_version(), ci);
    let code = combine_all(findings.iter().map(|f| f.effect)).exit_code();
    print_out(&match format {
        Format::Json => {
            let shown = serde_json::json!({"exit_code": code, "findings": findings});
            format!("{shown:#}\n")
        }
        Format::Human => {
            let text: String = findings.iter().map(|f| render_error(f, cat)).collect();
            let verdict = cat.render(&format!("verdict-{code}"), &params(&[]));
            format!("{text}check self: {code} {verdict}\n")
        }
    });
    code
}
