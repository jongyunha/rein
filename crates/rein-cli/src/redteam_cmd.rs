//! `rein redteam`.

use std::path::Path;
use std::sync::atomic::AtomicBool;

use rein_core::outcome::Finding;
use rein_core::redteam::{Case, CaseResult, CaseState, RedteamRequest, Report, redteam};
use rein_core::rules;

use crate::catalog::Catalog;
use crate::cli::{Format, print_out};
use crate::render::{params, printable, render_error};

pub(crate) fn run(
    only: Option<&str>,
    interrupt: &'static AtomicBool,
    format: Format,
    cat: &Catalog,
) -> i32 {
    let report = match std::env::current_exe() {
        Ok(rein) => {
            let req = RedteamRequest {
                start_dir: Path::new("."),
                only,
                rein,
                interrupt: Some(interrupt),
            };
            redteam(&req, |case, result| {
                if format == Format::Human {
                    print_out(&line(case, result, cat));
                }
            })
        }
        Err(e) => {
            let finding = Finding::new(&rules::ARG_REDTEAM, "redteam-no-verdict")
                .param("name", only.unwrap_or("*"))
                .param("detail", e.to_string());
            Report {
                exit_code: finding.effect.exit_code(),
                cases: vec![],
                findings: vec![finding],
            }
        }
    };
    let code = report.exit_code;
    print_out(&match format {
        Format::Json => {
            let json = serde_json::to_string_pretty(&report).expect("report serializes");
            json + "\n"
        }
        Format::Human => {
            let problems = report.findings.iter().map(|f| render_error(f, cat));
            let verdict = cat.render(&format!("verdict-{code}"), &params(&[]));
            format!(
                "{}redteam: {code} {verdict}\n",
                problems.collect::<String>()
            )
        }
    });
    code
}

fn line(case: &Case, result: &CaseResult, cat: &Catalog) -> String {
    let outcome = |exit: i32, rules: &[String]| format!("{exit} {}", rules.join(", "));
    let text = match &result.state {
        CaseState::Blocked => cat.render("redteam-is-blocked", &params(&[("name", &case.name)])),
        CaseState::NotBlocked { exit, rules } => {
            let expected = outcome(case.exit, &case.rules);
            let got = outcome(*exit, rules);
            let values = [
                ("name", case.name.as_str()),
                ("expected", expected.trim()),
                ("got", got.trim()),
            ];
            cat.render("redteam-gets-through", &params(&values))
        }
    };
    printable(format!("{text}\n"))
}
