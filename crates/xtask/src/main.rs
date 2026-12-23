use std::path::Path;

use xtask::{docs, release};

const USAGE: &str = "usage: cargo xtask docs [--release | --update [<English page>...]]
       cargo xtask release-check <tag>";

fn main() {
    std::process::exit(match run() {
        Ok(code) => code,
        Err(e) => {
            eprintln!("xtask: {e}");
            2
        }
    });
}

fn run() -> std::io::Result<i32> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    match words[..] {
        ["docs"] => check(&root, false),
        ["docs", "--release"] => check(&root, true),
        ["docs", "--update", ..] => {
            let problems = docs::update(&root, &args[2..])?;
            for problem in &problems {
                eprintln!("{problem}");
            }
            Ok(i32::from(!problems.is_empty()))
        }
        ["release-check", tag] => {
            let problems = release::check(&root, tag)?;
            for problem in &problems {
                eprintln!("{problem}");
            }
            Ok(i32::from(!problems.is_empty()))
        }
        _ => {
            eprintln!("{USAGE}");
            Ok(2)
        }
    }
}

fn check(root: &Path, release: bool) -> std::io::Result<i32> {
    let problems = docs::check(root)?;
    let on_github = std::env::var_os("GITHUB_ACTIONS").is_some();
    for problem in &problems {
        if on_github {
            println!("{}", problem.annotation(release));
        } else {
            println!("{problem}");
        }
    }
    Ok(docs::exit_code(&problems, release))
}
