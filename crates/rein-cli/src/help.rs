//! The help and the explanations of wrong calls. clap speaks English only, so
//! it gives the names, and every word comes from the catalogs.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;

use clap::error::{ContextKind, ContextValue, ErrorKind};
use clap::{Arg, Command, CommandFactory, Error};

use crate::catalog::Catalog;
use crate::cli::Cli;
use crate::lang::Lang;
use crate::render::{params, printable};

/// The commands with their texts in the language of `cat`.
pub fn command(cat: &Catalog) -> Command {
    translated(&Texts::new(cat))
}

/// Every key that the help uses.
pub fn keys() -> BTreeSet<String> {
    let cat = Catalog::new(Lang::En);
    let texts = Texts::new(&cat);
    translated(&texts);
    texts.used.into_inner()
}

struct Texts<'a> {
    cat: &'a Catalog,
    used: RefCell<BTreeSet<String>>,
}

impl Texts<'_> {
    fn new(cat: &Catalog) -> Texts<'_> {
        let used = RefCell::default();
        Texts { cat, used }
    }

    fn find(&self, key: &str, values: &[(&str, &str)]) -> Option<String> {
        let text = self.cat.try_render(key, &params(values)).ok()?;
        self.used.borrow_mut().insert(key.to_string());
        Some(text)
    }

    /// A missing key shows itself.
    fn get(&self, key: &str) -> String {
        self.find(key, &[]).unwrap_or_else(|| key.to_string())
    }
}

fn translated(texts: &Texts) -> Command {
    // Not after the name of the file, which is rein.exe on Windows.
    let mut command = Cli::command().bin_name("rein");
    // Adds `help` and `--help`, which need a text too.
    command.build();
    let command = with_texts(command, "", texts);
    command.about(texts.get("help-about"))
}

/// `path` is what the keys of this command begin with, such as
/// `contract-new`; empty for rein itself.
fn with_texts(command: Command, path: &str, texts: &Texts) -> Command {
    let of_command = |arg: &str| match path {
        "" => format!("help-{arg}"),
        _ => format!("help-{path}-{arg}"),
    };
    let usage = texts.get("help-usage");
    let mut command = command
        .subcommand_help_heading(texts.get("help-commands"))
        .help_template(format!(
            "{{about-with-newline}}\n{usage}: {{usage}}\n\n{{all-args}}\n"
        ))
        .mut_args(|arg| {
            let id = arg.get_id().as_str().replace('_', "-");
            let own = texts.find(&of_command(&format!("arg-{id}")), &[]);
            let text = own.unwrap_or_else(|| texts.get(&format!("help-arg-{id}")));
            with_values(arg, text, &of_command("value"), texts)
        });
    let children = command.get_subcommands();
    let names: Vec<String> = children.map(|c| c.get_name().to_string()).collect();
    for name in names {
        command = command.mut_subcommand(&name, |child| {
            // It repeats all the others, only to name them.
            if name == "help" {
                return child.about(texts.get("help-help"));
            }
            let path = of_command(&name);
            let child = child.about(texts.get(&path));
            with_texts(child, &path["help-".len()..], texts)
        });
    }
    command
}

fn with_values(arg: Arg, mut text: String, value_key: &str, texts: &Texts) -> Arg {
    let heading = if arg.is_positional() {
        "help-arguments"
    } else {
        "help-options"
    };
    if !arg.get_action().takes_values() {
        return arg.help(text).help_heading(texts.get(heading));
    }
    for default in arg.get_default_values() {
        let default = default.to_string_lossy();
        let note = texts.find("help-default", &[("value", &default)]);
        text = format!("{text} {}", note.unwrap_or_default());
    }
    let values = arg.get_possible_values();
    let names: Vec<&str> = values.iter().map(|value| value.get_name()).collect();
    let explained: Option<String> = names
        .iter()
        .map(|name| {
            let explained = texts.find(&format!("{value_key}-{name}"), &[])?;
            Some(format!("\n- {name}: {explained}"))
        })
        .collect();
    if let (Some(lines), false) = (explained, names.is_empty()) {
        text += &lines;
    } else if !names.is_empty() {
        let note = texts.find("help-values", &[("values", &names.join(", "))]);
        text = format!("{text} {}", note.unwrap_or_default());
    }
    arg.help(text)
        .help_heading(texts.get(heading))
        .hide_default_value(true)
        .hide_possible_values(true)
}

/// What is wrong with a call, and what would be right.
pub fn explain(error: &Error, args: &[OsString], cat: &Catalog) -> String {
    let (command, help) = called(args);
    let get = |kind| error.get(kind).map(shown).filter(|text| !text.is_empty());
    let line = |key: &str, values: &[(&str, &str)]| cat.render(key, &params(values));
    let arg = get(ContextKind::InvalidArg).unwrap_or_default();
    let what = match error.kind() {
        ErrorKind::InvalidSubcommand => {
            let value = get(ContextKind::InvalidSubcommand).unwrap_or_default();
            line("call-unknown-command", &[("value", &value)])
        }
        ErrorKind::MissingSubcommand => line("call-missing-command", &[]),
        ErrorKind::UnknownArgument => line("call-unknown-option", &[("arg", &arg)]),
        ErrorKind::MissingRequiredArgument => line("call-missing", &[("arg", &arg)]),
        ErrorKind::InvalidValue | ErrorKind::ValueValidation => {
            match get(ContextKind::InvalidValue) {
                Some(value) => line("call-wrong-value", &[("arg", &arg), ("value", &value)]),
                None => line("call-no-value", &[("arg", &arg)]),
            }
        }
        ErrorKind::ArgumentConflict => match get(ContextKind::PriorArg) {
            Some(other) if other != arg => {
                line("call-conflict", &[("arg", &arg), ("other", &other)])
            }
            _ => line("call-twice", &[("arg", &arg)]),
        },
        ErrorKind::TooManyValues => line("call-takes-no-value", &[("arg", &arg)]),
        ErrorKind::InvalidUtf8 => line("call-not-utf8", &[]),
        // Not a call that rein's own options can lead to. Rather in English
        // than not at all.
        _ => {
            let detail = error.to_string();
            let detail = detail.lines().next().unwrap_or_default();
            let detail = detail.trim_start_matches("error: ");
            line("call-other", &[("detail", detail)])
        }
    };
    let suggestions = [
        ContextKind::SuggestedSubcommand,
        ContextKind::SuggestedArg,
        ContextKind::SuggestedValue,
    ];
    let is_hidden = |name: &String| {
        let found = command.find_subcommand(name);
        found.is_some_and(Command::is_hide_set)
    };
    let suggestion = suggestions.into_iter().find_map(get);
    let suggestion = suggestion.filter(|name| !is_hidden(name));
    let is_command = match error.kind() {
        ErrorKind::InvalidSubcommand => suggestion.is_none(),
        kind => kind == ErrorKind::MissingSubcommand,
    };
    let commands = command.get_subcommands().filter(|c| !c.is_hide_set());
    let commands: Vec<&str> = commands.map(Command::get_name).collect();
    let commands = (is_command && !commands.is_empty()).then(|| commands.join(", "));
    let values = get(ContextKind::ValidValue).or(commands);
    let mut lines = vec![what];
    lines.extend(suggestion.map(|value| line("call-suggestion", &[("value", &value)])));
    lines.extend(values.map(|values| line("call-values", &[("values", &values)])));
    lines.push(line("call-help", &[("command", &help)]));
    printable(lines.join("\n") + "\n")
}

fn shown(value: &ContextValue) -> String {
    match value {
        ContextValue::Strings(all) => all.join(", "),
        ContextValue::None => String::new(),
        other => other.to_string(),
    }
}

/// The command that `args` lead to, and the call that shows its help. clap
/// does not tell for every error.
fn called(args: &[OsString]) -> (Command, String) {
    let mut command = Cli::command();
    let mut words = vec!["rein".to_string()];
    for arg in args.iter().skip(1).take_while(|arg| *arg != "--") {
        if let Some(child) = command.find_subcommand(arg).cloned() {
            words.push(child.get_name().to_string());
            command = child;
        }
    }
    words.push("--help".to_string());
    (command, words.join(" "))
}
