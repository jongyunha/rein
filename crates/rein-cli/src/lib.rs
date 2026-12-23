//! rein command-line interface: argument parsing, language selection and
//! human rendering. The verdict itself lives in `rein-core`.

pub mod catalog;
mod check_cmd;
mod cli;
mod contract_cmd;
mod doctor_cmd;
mod escapes_cmd;
pub mod help;
mod init_cmd;
pub mod lang;
pub mod redteam_cmd;
mod render;
mod rules_cmd;
mod setup_cmd;

pub use cli::run;
