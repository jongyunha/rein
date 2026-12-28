//! What the documents say, compared with what rein does.

mod common;

mod github {
    use std::collections::{BTreeMap, BTreeSet};
    use std::path::{Path, PathBuf};
    use std::sync::LazyLock;

    use clap::error::ErrorKind;
    use regex::Regex;
    use rein_cli::catalog::{Catalog, catalog_sources};
    use rein_cli::help;
    use rein_cli::lang::Lang;
    use rein_core::config::{CONFIG_SCHEMA, Config};
    use rein_core::contract::Contract;
    use rein_core::rules;
    use serde_json::Value;

    use super::common::rein_root;

    const SITE: &str = env!("CARGO_PKG_REPOSITORY");
    const REFERENCE: &str = "configuration.md";

    /// The pages for people, English and Korean, by their path.
    fn pairs() -> Vec<(String, String)> {
        fn walk(folder: &Path, prefix: &str, found: &mut Vec<String>) {
            for entry in std::fs::read_dir(folder).unwrap() {
                let path = entry.unwrap().path();
                let name = path.file_name().unwrap().to_str().unwrap();
                if path.is_dir() {
                    walk(&path, &format!("{prefix}{name}/"), found);
                } else if name.ends_with(".md") {
                    found.push(format!("{prefix}{name}"));
                }
            }
        }
        let mut names = vec![];
        walk(&rein_root().join("docs/en"), "", &mut names);
        let pages = names
            .iter()
            .map(|name| (format!("docs/en/{name}"), format!("docs/ko/{name}")));
        let top = ["README", "CONTRIBUTING"].map(|n| (format!("{n}.md"), format!("{n}.ko.md")));
        let left = ["AGENTS.md", "TRUST.md"]
            .map(|n| (format!("templates/en/{n}"), format!("templates/ko/{n}")));
        pages.chain(top).chain(left).collect()
    }

    fn all_pages() -> Vec<String> {
        let own = ["AGENTS.md", "TRUST.md"].map(String::from);
        let pairs = pairs().into_iter().flat_map(|(en, ko)| [en, ko]);
        pairs.chain(own).collect()
    }

    fn read(path: &str) -> String {
        let text = std::fs::read_to_string(rein_root().join(path));
        text.unwrap_or_else(|e| panic!("{path}: {e}"))
            .replace("\r\n", "\n")
    }

    struct Page {
        /// Depth and text.
        headings: Vec<(usize, String)>,
        /// What stands behind the fence, and the lines.
        blocks: Vec<(String, String)>,
        /// Everything else.
        prose: String,
    }

    fn page(path: &str) -> Page {
        let mut page = Page {
            headings: vec![],
            blocks: vec![],
            prose: String::new(),
        };
        let mut fence: Option<usize> = None;
        for line in read(path).lines() {
            let text = line.trim_start();
            let opens = text.strip_prefix("```");
            match (fence, opens) {
                (None, Some(info)) => {
                    fence = Some(line.len() - text.len());
                    page.blocks.push((info.trim().to_string(), String::new()));
                }
                (Some(_), Some("")) => fence = None,
                (Some(indent), _) => {
                    let line = line.get(indent..).unwrap_or(text);
                    let (_, block) = page.blocks.last_mut().unwrap();
                    *block += &format!("{line}\n");
                }
                (None, None) => {
                    let depth = line.bytes().take_while(|b| *b == b'#').count();
                    if depth > 0
                        && let Some(title) = line[depth..].strip_prefix(' ')
                    {
                        page.headings.push((depth, title.trim().to_string()));
                    }
                    page.prose += &format!("{line}\n");
                }
            }
        }
        assert!(fence.is_none(), "{path}: a code block has no end");
        page
    }

    /// Code in the running text. It may go on in the next line.
    fn inline_code(prose: &str) -> Vec<String> {
        static CODE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"`([^`]+)`").unwrap());
        let found = CODE.captures_iter(prose);
        found
            .map(|c| c[1].split_whitespace().collect::<Vec<_>>().join(" "))
            .collect()
    }

    /// The words of a line for a shell; it only has to know double quotes.
    fn words(line: &str) -> Vec<String> {
        let mut words = vec![];
        for (i, part) in line.split('"').enumerate() {
            if i % 2 == 1 {
                words.push(part.to_string());
            } else {
                words.extend(part.split_whitespace().map(String::from));
            }
        }
        words
    }

    /// What is wrong with a call of rein. In running text a command may be
    /// named without all that it needs.
    fn call_error(line: &str, is_complete: bool) -> Option<String> {
        static BLANK: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<[^<>]+>").unwrap());
        let line = BLANK.replace_all(line, "x");
        let command = help::command(&Catalog::new(Lang::En));
        let error = command.try_get_matches_from(words(&line)).err()?;
        let is_fine = match error.kind() {
            ErrorKind::DisplayHelp | ErrorKind::DisplayVersion => true,
            ErrorKind::MissingRequiredArgument
            | ErrorKind::MissingSubcommand
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand => !is_complete,
            _ => false,
        };
        (!is_fine).then(|| format!("{line}: {:?}", error.kind()))
    }

    fn is_call(code: &str) -> bool {
        ["rein ", "target/debug/rein "]
            .iter()
            .any(|program| code.starts_with(program))
    }

    /// Every option of rein and its subcommands.
    fn options(command: &clap::Command) -> BTreeSet<String> {
        let own = command.get_arguments().filter_map(|arg| arg.get_long());
        let own = own.map(|name| format!("--{name}"));
        let below = command.get_subcommands().flat_map(options);
        own.chain(below).collect()
    }

    #[test]
    fn ac_074_the_documents_are_true_about_commands() {
        assert!(call_error("rein verify full --moed commit", false).is_some());
        assert!(call_error("rein verify", true).is_some());
        assert!(call_error("target/debug/rein redteam", true).is_none());
        let options = options(&help::command(&Catalog::new(Lang::En)));
        assert!(options.contains("--no-owner-review") && options.contains("--lang"));
        // Of `cargo xtask docs` and `cargo nextest`.
        let others = ["--update", "--workspace"];
        let mut wrong = vec![];
        let mut count = 0;
        for path in all_pages() {
            let page = page(&path);
            let shell = page.blocks.iter().filter(|(info, _)| info == "sh");
            let lines = shell.flat_map(|(_, text)| text.lines().map(str::trim));
            let lines = lines.filter(|line| is_call(line));
            let calls = lines.map(|line| (line.to_string(), true));
            let inline = inline_code(&page.prose);
            let named = inline.iter().filter(|c| is_call(c) && !c.contains('='));
            for (line, is_complete) in calls.chain(named.map(|code| (code.clone(), false))) {
                count += 1;
                let error = call_error(&line, is_complete);
                wrong.extend(error.map(|e| format!("{path}: {e}")));
            }
            for code in inline.iter().filter(|code| code.starts_with("--")) {
                let name = code.split([' ', '=']).next().unwrap();
                if !options.contains(name) && !others.contains(&name) {
                    wrong.push(format!("{path}: rein has no {name}"));
                }
            }
        }
        assert!(count > 100, "{count}");
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn ac_074_the_documents_are_true_about_files() {
        let mut configs = 0;
        for path in all_pages() {
            let blocks = page(&path).blocks.into_iter();
            let blocks: Vec<String> = blocks
                .filter(|(info, _)| info == "toml")
                .map(|(_, text)| text)
                .collect();
            // Its examples are the parts of one file.
            if path.ends_with(REFERENCE) {
                configs += 1;
                Config::from_toml_str(&blocks.concat()).unwrap_or_else(|e| panic!("{path}: {e:?}"));
                continue;
            }
            for text in blocks {
                if text.contains("rein = \"") {
                    configs += 1;
                    Config::from_toml_str(&text).unwrap_or_else(|e| panic!("{path}: {e:?}"));
                } else if text.contains("covers = ") {
                    Contract::parse("example", text.as_bytes(), b"# x\n\nText.\n")
                        .unwrap_or_else(|e| panic!("{path}: {e}\n{text}"));
                } else {
                    let others = ["[profile.ci", "[tool.pytest"];
                    let is_known = others.iter().any(|sign| text.contains(sign));
                    assert!(is_known, "{path}: what is this?\n{text}");
                }
            }
        }
        assert!(configs >= 6, "{configs}");
    }

    /// The version that they tell people to write is the one they are about.
    #[test]
    fn ac_074_the_documents_are_true_about_the_version() {
        let written =
            Regex::new(r#"(?:rein = "=|jongyunha/rein@v|--tag v|REIN_VERSION=)([0-9][^"\s`]*)"#)
                .unwrap();
        let mut count = 0;
        for path in all_pages() {
            let text = read(&path);
            for found in written.captures_iter(&text) {
                count += 1;
                assert_eq!(&found[1], env!("CARGO_PKG_VERSION"), "{path}");
            }
        }
        assert!(count > 6, "{count}");
    }

    /// `check.results.junit` for each value that `rein.toml` can hold.
    fn schema_keys() -> BTreeSet<String> {
        fn walk(node: &Value, defs: &Value, path: &str, found: &mut BTreeSet<String>) {
            if let Some(choices) = node["oneOf"].as_array() {
                for choice in choices {
                    walk(choice, defs, path, found);
                }
                return;
            }
            let named = node["$ref"].as_str().or(node["items"]["$ref"].as_str());
            let node = match named {
                Some(name) => &defs[name.strip_prefix("#/$defs/").unwrap()],
                None => node,
            };
            let Some(children) = node["properties"].as_object() else {
                found.insert(path.to_string());
                return;
            };
            for (key, child) in children {
                let path = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                walk(child, defs, &path, found);
            }
        }
        let schema: Value = serde_json::from_str(CONFIG_SCHEMA).unwrap();
        let mut found = BTreeSet::new();
        walk(&schema, &schema["$defs"], "", &mut found);
        found
    }

    /// The first column of the tables, with the last one, which is the default;
    /// the heading names the table of TOML.
    fn documented_keys(path: &str) -> BTreeMap<String, String> {
        let table = Regex::new(r"^#+ `\[+([a-z]+)\]+`").unwrap();
        let row = Regex::new(r"^\| `([a-z_.]+)` \|.*\| ([^|]+) \|$").unwrap();
        let (mut found, mut at) = (BTreeMap::new(), String::new());
        for line in page(path).prose.lines() {
            if let Some(name) = table.captures(line) {
                at = format!("{}.", &name[1]);
            } else if line.starts_with('#') {
                at.clear();
            } else if let Some(cells) = row.captures(line) {
                let key = format!("{at}{}", &cells[1]);
                let default = cells[2].to_string();
                let earlier = found.insert(key.clone(), default);
                assert!(earlier.is_none(), "{path}: {key} twice");
            }
        }
        found
    }

    #[test]
    fn ac_074_the_documents_are_true_about_every_key() {
        let keys = schema_keys();
        assert!(keys.contains("check.results.junit") && keys.contains("lang"));
        let least = "rein = \"=0.1.0\"\n[[check]]\nid = \"a\"\nprogram = \"a\"\n";
        let least = Config::from_toml_str(least).unwrap();
        let check = &least.checks[0];
        let minutes = check.timeout.as_secs() / 60;
        let defaults = [
            ("check.timeout", format!("`{minutes}m`")),
            (
                "check.kind",
                format!("`{:?}`", check.kind).to_ascii_lowercase(),
            ),
            ("check.exit.pass", format!("`{}`", check.exit.pass[0])),
            ("enforce.server", format!("`{}`", least.server)),
        ];
        for lang in ["en", "ko"] {
            let path = format!("docs/{lang}/{REFERENCE}");
            let documented = documented_keys(&path);
            assert_eq!(documented.keys().cloned().collect::<BTreeSet<_>>(), keys);
            for (key, default) in &defaults {
                let said = &documented[*key];
                assert!(said.starts_with(default), "{path}: {key}: {said}");
            }
        }
    }

    #[test]
    fn ac_074_the_documents_are_true_about_rules() {
        let written = Regex::new(r"CORE-[A-Z]+-[0-9]+").unwrap();
        let mut count = 0;
        for path in all_pages() {
            for id in written.find_iter(&read(&path)) {
                count += 1;
                assert!(rules::find(id.as_str()).is_some(), "{path}: {id:?}");
            }
        }
        assert!(count > 10, "{count}");
    }

    /// What rein prints is shown as it prints it for somebody who reads this
    /// page.
    #[test]
    fn ac_074_the_documents_are_true_about_the_output() {
        let mut count = 0;
        for (en, ko) in pairs() {
            for (path, own, other) in [(en, Lang::En, Lang::Ko), (ko, Lang::Ko, Lang::En)] {
                let [own, other] = [own, other].map(Catalog::new);
                let blocks = page(&path).blocks.into_iter();
                for (_, text) in blocks.filter(|(info, _)| info == "text") {
                    let none = BTreeMap::new();
                    for key in ["verdict-0", "verdict-1", "verdict-3", "status-pass"] {
                        let words = text.lines().filter(|l| l.starts_with(['v', ' ']));
                        let words: Vec<_> = words.collect();
                        let has = |cat: &Catalog| {
                            let said = cat.render(key, &none);
                            words.iter().any(|line| {
                                line.trim_start().starts_with(&said) || line.ends_with(&said)
                            })
                        };
                        count += usize::from(has(&own));
                        assert!(!has(&other), "{path}: {key} of the other language\n{text}");
                    }
                }
            }
        }
        assert!(count >= 10, "{count}");
    }

    /// As GitHub makes it from a heading.
    fn anchor(title: &str) -> String {
        let kept = title.to_lowercase().chars().collect::<Vec<_>>();
        let kept = kept
            .into_iter()
            .filter(|c| c.is_alphanumeric() || " -_".contains(*c));
        kept.collect::<String>().replace(' ', "-")
    }

    /// What is wrong with a link from `from`, unless it leaves this repository.
    fn link_error(from: &str, link: &str) -> Option<String> {
        let ours = [format!("{SITE}/blob/main/"), format!("{SITE}/tree/main/")];
        let ours = ours
            .iter()
            .find_map(|site| link.strip_prefix(site.as_str()));
        if ours.is_none() && link.contains("://") {
            return None;
        }
        let (file, title) = match ours.unwrap_or(link).split_once('#') {
            Some((file, title)) => (file, Some(title)),
            None => (ours.unwrap_or(link), None),
        };
        let root = rein_root();
        let target: PathBuf = match (ours, file) {
            (Some(_), _) => root.join(file),
            (None, "") => root.join(from),
            (None, _) => root.join(from).parent().unwrap().join(file),
        };
        if !target.exists() {
            return Some(format!("{from}: {link} is not there"));
        }
        let title = title?;
        let target = target.canonicalize().unwrap();
        let target = target.strip_prefix(root.canonicalize().unwrap()).unwrap();
        let headings = page(target.to_str().unwrap()).headings;
        let is_there = headings.iter().any(|(_, text)| anchor(text) == title);
        (!is_there).then(|| format!("{from}: {link} has no such heading"))
    }

    fn both((en, ko): (String, String)) -> [(String, String); 2] {
        [(en.clone(), ko.clone()), (ko, en)]
    }

    fn is_korean(path: &str) -> bool {
        path.contains("/ko/") || path.ends_with(".ko.md")
    }

    /// The page of [`pairs`] or its like that a link leads to, by its path. The
    /// texts at the top that are English only have a Korean template.
    fn target(from: &str, link: &str) -> Option<String> {
        let file = link.split('#').next().unwrap();
        if file.is_empty() || file.contains("://") || !file.ends_with(".md") {
            return None;
        }
        let root = rein_root().canonicalize().unwrap();
        let path = root.join(from).parent().unwrap().join(file);
        let path = path.canonicalize().ok()?;
        let path = path.strip_prefix(&root).unwrap().to_str().unwrap();
        // It is for people who work on rein, and there is only the English one.
        (path != "AGENTS.md").then(|| path.replace('\\', "/"))
    }

    #[test]
    fn ac_074_the_documents_are_true_about_links() {
        assert_eq!(anchor("`[[check]]`: 검사 하나"), "check-검사-하나");
        assert!(link_error("README.md", "nowhere.md").is_some());
        assert!(link_error("README.md", "TRUST.md#nothing").is_some());
        let written = Regex::new(r"\]\(([^)\s]+)\)").unwrap();
        let bare = Regex::new(r"https://github\.com/[^\s)>`]+").unwrap();
        let mut wrong = vec![];
        let translated: BTreeMap<String, String> = pairs().into_iter().flat_map(both).collect();
        for path in all_pages() {
            // `init` puts it into another repository.
            let is_template = path.starts_with("templates/");
            let text = page(&path).prose;
            let links: Vec<_> = written
                .captures_iter(&text)
                .map(|c| c[1].to_string())
                .collect();
            assert!(!is_template || links.is_empty(), "{path}: {links:?}");
            for link in links {
                wrong.extend(link_error(&path, &link));
                // A page leads to pages in its own language; its first line
                // leads to itself in the other one.
                let target = target(&path, &link);
                let is_itself = translated.get(&path) == target.as_ref();
                let head = text.lines().next().is_some_and(|line| line.contains(&link));
                let changes = target.is_some_and(|t| is_korean(&t) != is_korean(&path));
                if changes && translated.contains_key(&path) && !(is_itself && head) {
                    wrong.push(format!("{path}: {link} changes the language"));
                }
            }
        }
        for lang in [Lang::En, Lang::Ko] {
            for text in catalog_sources(lang) {
                for link in bare.find_iter(text) {
                    wrong.extend(link_error("i18n", link.as_str()));
                    let own = format!("/docs/{}/", lang.tag());
                    if link.as_str().contains("/docs/") && !link.as_str().contains(&own) {
                        wrong.push(format!("i18n: {} changes the language", link.as_str()));
                    }
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Output is in the language of the page; all other code is the same.
    #[test]
    fn ac_074_the_documents_are_the_same_in_both_languages() {
        for (en, ko) in pairs() {
            let (a, b) = (page(&en), page(&ko));
            let depths = |page: &Page| page.headings.iter().map(|(d, _)| *d).collect::<Vec<_>>();
            assert_eq!(depths(&a), depths(&b), "{en}");
            let code = |page: Page| {
                let blocks = page.blocks.into_iter();
                let blocks = blocks.map(|(info, text)| match &*info {
                    "text" => (info, String::new()),
                    _ => (info, text),
                });
                blocks.collect::<Vec<_>>()
            };
            assert_eq!(code(a), code(b), "{en}");
        }
    }

    #[test]
    fn ac_074_the_documents_are_true_about_the_download() {
        let script = read("install.sh");
        let values: BTreeMap<_, _> = script.lines().filter_map(|l| l.split_once('=')).collect();
        let repo = values["repo"].replace("$name", values["name"]);
        assert_eq!(repo, SITE);
        assert!(read("install.ps1").contains(&format!("$repo = '{repo}'\n")));
        let from = format!("{repo}/releases/latest/download");
        for path in ["README.md", "README.ko.md"] {
            let blocks = page(path).blocks;
            let has = |line: String| blocks.iter().any(|(_, text)| text.contains(&line));
            assert!(
                has(format!("curl -fsSL {from}/install.sh | sh\n")),
                "{path}"
            );
            assert!(has(format!("irm {from}/install.ps1 | iex\n")), "{path}");
        }
        let release = read(".github/workflows/release.yml");
        for file in ["install.sh", "install.ps1"] {
            assert!(release.contains(file));
        }
    }
}
