//! Whether every page is there in English and Korean, and whether the Korean
//! one still says what the English one says. Only people can tell the second,
//! so `docs/i18n-manifest.toml` keeps what both were when they last did.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::io::{Error, ErrorKind, Result};
use std::path::Path;

use sha2::{Digest, Sha256};

const MANIFEST: &str = "docs/i18n-manifest.toml";
const HEADER: &str = "# Written by `cargo xtask docs --update`: the hashes of both texts when the\n\
                      # Korean one last matched the English one.\n";
/// Pages beside the code, whose Korean version is `<name>.ko.md`.
const AT_THE_TOP: [&str; 2] = ["CONTRIBUTING", "README"];

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Problem {
    /// The page that the other language has.
    Missing(String),
    /// The English page that changed since it was translated.
    Behind(String),
    /// The Korean page that changed alone since then.
    Unrecorded(String),
    /// The English page of a pair that the manifest does not know.
    Unknown(String),
}

impl Problem {
    fn path(&self) -> &str {
        match self {
            Problem::Missing(path)
            | Problem::Behind(path)
            | Problem::Unrecorded(path)
            | Problem::Unknown(path) => path,
        }
    }

    fn blocks(&self, release: bool) -> bool {
        release || matches!(self, Problem::Missing(_))
    }

    /// As GitHub Actions shows it beside the file.
    pub fn annotation(&self, release: bool) -> String {
        let level = if self.blocks(release) {
            "error"
        } else {
            "warning"
        };
        format!("::{level} file={}::{self}", self.path())
    }
}

impl fmt::Display for Problem {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Problem::Missing(path) => write!(
                f,
                "[REIN-I18N-003] {path} is missing, and the other language has it"
            ),
            Problem::Behind(path) => write!(
                f,
                "[REIN-I18N-004] {path} changed since it was translated: change the Korean page \
                 too and run `cargo xtask docs --update`, or `--update {path}` if it still fits"
            ),
            Problem::Unrecorded(path) => write!(
                f,
                "[REIN-I18N-004] {path} changed: run `cargo xtask docs --update`, so that a later \
                 change of the English page is noticed"
            ),
            Problem::Unknown(path) => write!(
                f,
                "[REIN-I18N-004] nobody has said yet that the Korean page of {path} says the \
                 same: compare them and run `cargo xtask docs --update {path}`"
            ),
        }
    }
}

pub fn exit_code(problems: &[Problem], release: bool) -> i32 {
    i32::from(problems.iter().any(|problem| problem.blocks(release)))
}

/// Missing pages first, then the ones that are behind.
pub fn check(root: &Path) -> Result<Vec<Problem>> {
    let known = read_manifest(root)?;
    let mut problems = vec![];
    for (en, ko) in pairs(root)? {
        match (hash(root, &en)?, hash(root, &ko)?) {
            (None, _) => problems.push(Problem::Missing(en)),
            (_, None) => problems.push(Problem::Missing(ko)),
            (Some(now_en), Some(now_ko)) => match known.get(&en) {
                None => problems.push(Problem::Unknown(en)),
                Some(entry) if entry.en != now_en => problems.push(Problem::Behind(en)),
                Some(entry) if entry.ko != now_ko => problems.push(Problem::Unrecorded(ko)),
                Some(_) => {}
            },
        }
    }
    problems.sort();
    Ok(problems)
}

/// Takes down the pages that match: those whose Korean text changed as well,
/// and `fitting`, which a person has looked at. Returns what is left to do.
pub fn update(root: &Path, fitting: &[String]) -> Result<Vec<Problem>> {
    let known = read_manifest(root)?;
    let pairs = pairs(root)?;
    if let Some(path) = fitting.iter().find(|path| !pairs.contains_key(*path)) {
        return Err(invalid(format!("{path} is no English page")));
    }
    let mut entries = BTreeMap::new();
    for (en_path, ko_path) in pairs {
        let old = known.get(&en_path);
        let entry = match (hash(root, &en_path)?, hash(root, &ko_path)?) {
            (Some(en), Some(ko)) => {
                let now = Entry { en, ko };
                let matches = match old {
                    Some(old) => old.en == now.en || old.ko != now.ko,
                    // It has moved, and both of its texts are the same.
                    None => known.values().any(|entry| *entry == now),
                };
                if matches || fitting.contains(&en_path) {
                    Some(now)
                } else {
                    old.cloned()
                }
            }
            // For when the other page comes back.
            _ => old.cloned(),
        };
        entries.extend(entry.map(|entry| (en_path, entry)));
    }
    let lines = entries.iter().map(|(path, entry)| {
        let Entry { en, ko } = entry;
        format!("\n[\"{path}\"]\nen = \"{en}\"\nko = \"{ko}\"\n")
    });
    let text = HEADER.to_string() + &lines.collect::<String>();
    std::fs::write(root.join(MANIFEST), text)?;
    check(root)
}

#[derive(Clone, PartialEq)]
struct Entry {
    en: String,
    ko: String,
}

fn read_manifest(root: &Path) -> Result<BTreeMap<String, Entry>> {
    let text = match std::fs::read_to_string(root.join(MANIFEST)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(BTreeMap::new()),
        text => text?,
    };
    let table: toml::Table = text
        .parse()
        .map_err(|e| invalid(format!("{MANIFEST}: {e}")))?;
    let entries = table.into_iter().map(|(path, entry)| {
        let get = |name: &str| Some(entry.get(name)?.as_str()?.to_string());
        match (get("en"), get("ko")) {
            (Some(en), Some(ko)) => Ok((path, Entry { en, ko })),
            _ => Err(invalid(format!("{MANIFEST}: {path} needs `en` and `ko`"))),
        }
    });
    entries.collect()
}

/// English page → Korean page, for every page that exists in one of them.
fn pairs(root: &Path) -> Result<BTreeMap<String, String>> {
    let mut names = BTreeSet::new();
    for lang in ["en", "ko"] {
        list(&root.join("docs").join(lang), "", &mut names)?;
    }
    let pages = names.iter();
    let pages = pages.map(|name| (format!("docs/en/{name}"), format!("docs/ko/{name}")));
    let top = AT_THE_TOP.map(|name| (format!("{name}.md"), format!("{name}.ko.md")));
    let is_there = |path: &String| root.join(path).exists();
    let top = top
        .into_iter()
        .filter(|(en, ko)| is_there(en) || is_there(ko));
    Ok(pages.chain(top).collect())
}

fn list(folder: &Path, prefix: &str, names: &mut BTreeSet<String>) -> Result<()> {
    if !folder.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let name = entry.file_name();
        let name = name.to_str().ok_or_else(|| invalid(format!("{name:?}")))?;
        // Such as what Finder leaves behind.
        if name.starts_with('.') {
            continue;
        }
        let name = format!("{prefix}{name}");
        if entry.file_type()?.is_dir() {
            list(&entry.path(), &format!("{name}/"), names)?;
        } else {
            names.insert(name);
        }
    }
    Ok(())
}

/// Of a page with LF, so that a checkout on Windows has the same one.
fn hash(root: &Path, path: &str) -> Result<Option<String>> {
    let named = |e: &dyn fmt::Display| format!("{path}: {e}");
    let bytes = match std::fs::read(root.join(path)) {
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(None),
        bytes => bytes.map_err(|e| Error::new(e.kind(), named(&e)))?,
    };
    let bytes = if path.ends_with(".md") {
        let text = String::from_utf8(bytes).map_err(|e| invalid(named(&e)))?;
        text.replace("\r\n", "\n").into_bytes()
    } else {
        bytes
    };
    Ok(Some(hex::encode(Sha256::digest(bytes))))
}

fn invalid(detail: String) -> Error {
    Error::new(ErrorKind::InvalidData, detail)
}
