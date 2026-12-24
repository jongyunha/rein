//! Argument parsing and the commands.

use std::ffi::OsString;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use clap::error::ErrorKind;
use clap::{Args, FromArgMatches, Parser, Subcommand, ValueEnum};
use rein_core::config::{CONFIG_SCHEMA, read_lang_hint};
use rein_core::contract::CONTRACT_SCHEMA;
use rein_core::git::Git;
use rein_core::redteam::REDTEAM_SCHEMA;
use rein_core::snapshot::{Mode, default_mode};
use rein_core::summary::{SCHEMA_VERSION, SUMMARY_SCHEMA, Summary, VerifyProfile};
use rein_core::test_results::TEST_RESULTS_SCHEMA;
use rein_core::text::shown_version;
use rein_core::verify::{VerifyRequest, verify};

use crate::catalog::Catalog;
use crate::check_cmd;
use crate::contract_cmd;
use crate::doctor_cmd;
use crate::escapes_cmd;
use crate::help;
use crate::init_cmd::{self, InitArgs};
use crate::lang::{asked_for, os_locale, resolve_lang};
use crate::redteam_cmd;
use crate::render::{params, render_human};
use crate::rules_cmd;
use crate::setup_cmd;

pub(crate) const TOOL_ERROR: i32 = 2;

/// The version, and after a `+` the commit if build.rs knows it.
const BUILD: &str = env!("REIN_BUILD");

/// The texts of the help are in `i18n/*/cli.ftl`.
#[derive(Parser)]
#[command(name = "rein", version = shown_version(BUILD))]
pub(crate) struct Cli {
    #[command(subcommand)]
    command: Command,
    #[command(flatten)]
    output: OutputArgs,
}

#[derive(Args)]
struct OutputArgs {
    #[arg(long, global = true, value_name = "TAG")]
    lang: Option<String>,
    #[arg(long, global = true, value_enum, default_value_t = Format::Human)]
    format: Format,
}

#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Format {
    Human,
    Json,
}

#[derive(Subcommand)]
enum Command {
    Init(InitArgs),
    Setup,
    Doctor {
        #[arg(long, value_name = "REF")]
        base: Option<String>,
    },
    // What the hooks of `rein setup` call.
    #[command(subcommand, hide = true)]
    Hook(HookCommand),
    Verify {
        profile: ProfileArg,
        #[arg(long, value_enum)]
        mode: Option<ModeArg>,
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        #[arg(long = "contract", value_name = "ID")]
        contracts: Vec<String>,
        #[arg(long, conflicts_with = "contracts")]
        all: bool,
        // For `rein redteam`: judge as if there were work even if nothing
        // changed.
        #[arg(long, hide = true)]
        assume_work: bool,
    },
    #[command(subcommand)]
    Contract(ContractCommand),
    Escapes {
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        #[arg(long)]
        update_baseline: bool,
        #[arg(long, conflicts_with_all = ["base", "update_baseline"])]
        markers: bool,
    },
    #[command(subcommand)]
    Check(CheckCommand),
    Rules {
        id: Option<String>,
    },
    Redteam {
        #[arg(long, value_name = "NAME")]
        case: Option<String>,
    },
    Render {
        path: PathBuf,
    },
    Schema {
        name: SchemaName,
    },
}

#[derive(Subcommand)]
enum ContractCommand {
    New {
        id: String,
        #[arg(long)]
        chore: bool,
    },
    Status {
        #[arg(long, value_name = "REF")]
        base: Option<String>,
        #[arg(long = "contract", value_name = "ID")]
        contracts: Vec<String>,
    },
}

#[derive(Subcommand)]
enum HookCommand {
    PrePush {
        // Leave stdin to others, and judge HEAD whatever is pushed.
        #[arg(long)]
        head: bool,
        // The name and the URL of the remote.
        remote: Vec<String>,
    },
}

#[derive(Subcommand)]
enum CheckCommand {
    #[command(name = "self")]
    Itself,
}

#[derive(Clone, Copy, ValueEnum)]
enum ProfileArg {
    Dev,
    Fast,
    Full,
}

#[derive(Clone, Copy, ValueEnum)]
enum ModeArg {
    Worktree,
    Commit,
}

#[derive(Clone, Copy, ValueEnum)]
enum SchemaName {
    Summary,
    TestResults,
    Config,
    Contract,
    Redteam,
}

static INTERRUPTED: AtomicBool = AtomicBool::new(false);

pub fn run() -> i32 {
    let args: Vec<OsString> = std::env::args_os().collect();
    let cat = catalog(asked_for(&args).as_deref());
    let parsed = help::command(&cat).try_get_matches_from(&args);
    let cli = match parsed.and_then(|mut found| Cli::from_arg_matches_mut(&mut found)) {
        Ok(cli) => cli,
        Err(e) => {
            // Help was asked for, or a call without a command shows it.
            if e.exit_code() == 0 || e.kind() == ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
            {
                let _ = e.print();
            } else {
                eprint!("{}", help::explain(&e, &args, &cat));
            }
            return e.exit_code();
        }
    };
    match cli.command {
        Command::Schema { name } => {
            print_out(match name {
                SchemaName::Summary => SUMMARY_SCHEMA,
                SchemaName::TestResults => TEST_RESULTS_SCHEMA,
                SchemaName::Config => CONFIG_SCHEMA,
                SchemaName::Contract => CONTRACT_SCHEMA,
                SchemaName::Redteam => REDTEAM_SCHEMA,
            });
            0
        }
        Command::Init(args) => {
            let request = |base| request(VerifyProfile::Full, None, base, vec![]);
            let format = cli.output.format;
            init_cmd::init(args, &request, format, &cat)
        }
        Command::Setup => setup_cmd::setup(cli.output.format, &cat),
        Command::Doctor { base } => doctor_cmd::doctor(base.as_deref(), cli.output.format, &cat),
        Command::Hook(HookCommand::PrePush { head, remote }) => {
            let verify = |base| {
                let mode = Some(ModeArg::Commit);
                let mut req = request(VerifyProfile::Fast, mode, base, vec![]);
                req.in_hook = true;
                run_verify(&req, cli.output.format, &cat)
            };
            let remote = remote.first().map_or("origin", String::as_str);
            setup_cmd::pre_push(remote, head, verify, &cat)
        }
        Command::Contract(command) => {
            let format = cli.output.format;
            match command {
                ContractCommand::New { id, chore } => contract_cmd::new(&id, chore, format, &cat),
                ContractCommand::Status { base, contracts } => {
                    contract_cmd::status(base.as_deref(), &contracts, format, &cat)
                }
            }
        }
        Command::Escapes {
            base,
            update_baseline,
            markers,
        } => {
            let format = cli.output.format;
            if markers {
                escapes_cmd::markers(format, &cat)
            } else if update_baseline {
                let req = request(VerifyProfile::Full, None, base, vec![]);
                escapes_cmd::update(&req, format, &cat)
            } else {
                escapes_cmd::show(base.as_deref(), format, &cat)
            }
        }
        Command::Check(CheckCommand::Itself) => {
            let ci = default_mode(env("CI").as_deref()) == Mode::Commit;
            check_cmd::self_check(cli.output.format, ci, &cat)
        }
        Command::Rules { id } => rules_cmd::rules(id.as_deref(), cli.output.format, &cat),
        Command::Redteam { case } => {
            redteam_cmd::run(case.as_deref(), interrupt_flag(), cli.output.format, &cat)
        }
        Command::Render { path } => render(&path, cli.output.format, &cat),
        Command::Verify {
            profile,
            mode,
            base,
            contracts,
            all,
            assume_work,
        } => {
            let profile = match profile {
                ProfileArg::Dev => VerifyProfile::Dev,
                ProfileArg::Fast => VerifyProfile::Fast,
                ProfileArg::Full => VerifyProfile::Full,
            };
            let mut req = request(profile, mode, base, contracts);
            req.assume_work = assume_work;
            req.whole_tree = all;
            run_verify(&req, cli.output.format, &cat)
        }
    }
}

/// Like `print!`, but a closed pipe (`rein ... | head`) does not panic, so
/// the exit code stays the verdict.
pub(crate) fn print_out(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(text.as_bytes()).and_then(|()| out.flush());
}

/// With the commit, which no comparison of versions looks at.
pub(crate) fn rein_version() -> semver::Version {
    semver::Version::parse(BUILD).expect("own version")
}

/// For files that ask for this version.
pub(crate) fn pinned_version() -> semver::Version {
    semver::Version::parse(env!("CARGO_PKG_VERSION")).expect("own version")
}

fn env(name: &str) -> Option<String> {
    std::env::var_os(name).map(|v| v.to_string_lossy().into_owned())
}

fn catalog(lang: Option<&str>) -> Catalog {
    let config_lang = Git::discover(Path::new("."))
        .ok()
        .and_then(|git| std::fs::read(git.root().join("rein.toml")).ok())
        .and_then(|bytes| read_lang_hint(&String::from_utf8_lossy(&bytes)));
    let choice = resolve_lang(
        lang,
        env("REIN_LANG").as_deref(),
        config_lang.as_deref(),
        os_locale().as_deref(),
    );
    let catalog = Catalog::new(choice.lang);
    if let Some(lang) = choice.warning {
        let text = catalog.render("warn-unsupported-lang", &params(&[("lang", &lang)]));
        eprintln!("{text}");
    }
    catalog
}

fn show(summary: &Summary, format: Format, catalog: &Catalog) {
    match format {
        Format::Human => print_out(&render_human(summary, catalog)),
        Format::Json => {
            let json = serde_json::to_string_pretty(summary).expect("summary serializes");
            print_out(&(json + "\n"));
        }
    }
}

fn run_verify(req: &VerifyRequest, format: Format, catalog: &Catalog) -> i32 {
    let (summary, _) = verify(req);
    show(&summary, format, catalog);
    summary.exit_code
}

/// Set by Ctrl-C from now on. Checks run in their own process group and
/// never see it, so rein stops them itself, which takes a few seconds at
/// most.
fn interrupt_flag() -> &'static AtomicBool {
    let _ = ctrlc::set_handler(|| INTERRUPTED.store(true, Ordering::SeqCst));
    &INTERRUPTED
}

/// For a command that runs checks.
fn request(
    profile: VerifyProfile,
    mode: Option<ModeArg>,
    base: Option<String>,
    contracts: Vec<String>,
) -> VerifyRequest {
    let env_mode = default_mode(env("CI").as_deref());
    VerifyRequest {
        start_dir: PathBuf::from("."),
        profile,
        mode: match mode {
            None => env_mode,
            Some(ModeArg::Worktree) => Mode::Worktree,
            Some(ModeArg::Commit) => Mode::Commit,
        },
        base,
        contracts,
        assume_work: false,
        whole_tree: false,
        ci: env_mode == Mode::Commit,
        in_hook: false,
        rein_version: rein_version(),
        path_env: std::env::var_os("PATH"),
        env_lookup: env,
        interrupt: Some(interrupt_flag()),
    }
}

fn render(path: &Path, format: Format, catalog: &Catalog) -> i32 {
    match read_summary(path) {
        Ok(summary) => {
            show(&summary, format, catalog);
            summary.exit_code
        }
        Err(problem) => {
            let shown = path.to_string_lossy();
            let text = match problem {
                Problem::Version(version) => catalog.render(
                    "render-unknown-schema",
                    &params(&[("path", &shown), ("version", &version)]),
                ),
                Problem::Unreadable(detail) => catalog.render(
                    "render-unreadable",
                    &params(&[("path", &shown), ("detail", &detail)]),
                ),
            };
            eprintln!("{text}");
            TOOL_ERROR
        }
    }
}

enum Problem {
    Version(String),
    Unreadable(String),
}

fn read_summary(path: &Path) -> Result<Summary, Problem> {
    let unreadable = |e: &dyn std::fmt::Display| Problem::Unreadable(e.to_string());
    let bytes = std::fs::read(path).map_err(|e| unreadable(&e))?;
    let value: serde_json::Value = serde_json::from_slice(&bytes).map_err(|e| unreadable(&e))?;
    // Checked first: another version may not even have the same fields.
    match value.get("schema_version") {
        Some(v) if *v == SCHEMA_VERSION => {}
        Some(v) => return Err(Problem::Version(v.to_string())),
        None => return Err(Problem::Unreadable("schema_version is missing".into())),
    }
    serde_json::from_value(value).map_err(|e| unreadable(&e))
}
