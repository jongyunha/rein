//! `rein doctor`.

use std::path::Path;

use rein_core::doctor::{Item, State, diagnose};

use crate::catalog::Catalog;
use crate::cli::{Format, TOOL_ERROR, print_out, rein_version};
use crate::render::{params, printable, render_error};

pub(crate) fn doctor(base: Option<&str>, format: Format, cat: &Catalog) -> i32 {
    let path_env = std::env::var_os("PATH");
    let items = match diagnose(Path::new("."), base, &rein_version(), path_env) {
        Ok(items) => items,
        Err(finding) => {
            if format == Format::Json {
                show(TOOL_ERROR, &[Item::problem("repository", finding)]);
            } else {
                eprint!("{}", render_error(&finding, cat));
            }
            return TOOL_ERROR;
        }
    };
    let code = i32::from(items.iter().any(|item| item.state == State::Problem));
    match format {
        Format::Json => show(code, &items),
        Format::Human => {
            let lines: String = items.iter().map(|item| line(item, cat)).collect();
            let end = cat.render(&format!("doctor-end-{code}"), &params(&[]));
            print_out(&printable(format!("{lines}{end}\n")));
        }
    }
    code
}

fn show(code: i32, items: &[Item]) {
    let shown = serde_json::json!({"schema_version": 1, "exit_code": code, "items": items});
    print_out(&format!("{shown:#}\n"));
}

fn line(item: &Item, cat: &Catalog) -> String {
    let state = cat.render(
        match item.state {
            State::Ok => "doctor-ok",
            State::Advice => "doctor-advice",
            State::Problem => "doctor-problem",
        },
        &params(&[]),
    );
    let text = match &item.finding {
        Some(finding) => render_error(finding, cat),
        None => cat.render(&item.key, &item.params),
    };
    let place = match &item.on {
        Some(base) => cat.render("doctor-on", &params(&[("base", base)])),
        None => String::new(),
    };
    format!("{state}{place}: {}\n", text.trim_end())
}
