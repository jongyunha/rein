//! `rein escapes`.

use std::path::Path;

use rein_core::escapes::{escapes_report, update_baseline};
use rein_core::markers::markers_report;
use rein_core::verify::VerifyRequest;

use crate::catalog::Catalog;
use crate::cli::{Format, rein_version};
use crate::contract_cmd::finish;
use crate::render::{render_error, render_escapes, render_markers, render_updates};

pub(crate) fn show(base: Option<&str>, format: Format, cat: &Catalog) -> i32 {
    let report = escapes_report(Path::new("."), base, &rein_version());
    finish(match report {
        Ok(report) => Ok(match format {
            Format::Human => render_escapes(&report, cat),
            Format::Json => pretty(serde_json::to_string_pretty(&report)),
        }),
        Err(finding) => Err(render_error(&finding, cat)),
    })
}

pub(crate) fn update(req: &VerifyRequest, format: Format, cat: &Catalog) -> i32 {
    finish(match update_baseline(req) {
        Ok(update) => Ok(match format {
            Format::Human => render_updates(&update, cat),
            Format::Json => pretty(serde_json::to_string_pretty(&update.sources)),
        }),
        Err(findings) => Err(findings.iter().map(|f| render_error(f, cat)).collect()),
    })
}

pub(crate) fn markers(format: Format, cat: &Catalog) -> i32 {
    finish(match markers_report(Path::new(".")) {
        Ok(report) => Ok(match format {
            Format::Human => render_markers(report.as_ref(), cat),
            Format::Json => pretty(serde_json::to_string_pretty(&report)),
        }),
        Err(finding) => Err(render_error(&finding, cat)),
    })
}

fn pretty(json: serde_json::Result<String>) -> String {
    json.expect("report serializes") + "\n"
}
