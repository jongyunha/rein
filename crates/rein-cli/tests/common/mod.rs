//! Shared helpers for integration tests: throwaway git repositories and the
//! fake check tool.
#![allow(dead_code)]

pub mod release;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use rein_cli::catalog::catalog_variables;
use rein_cli::lang::Lang;
use serde_json::Value;
use tempfile::TempDir;

/// Every finding in this output, if it is JSON, has the values that its texts
/// ask for, and the texts show all of them.
fn assert_texts_fit(stdout: &[u8]) {
    let said: Value = serde_json::from_slice(stdout).unwrap_or_default();
    for finding in said["findings"].as_array().into_iter().flatten() {
        let key = finding["message_key"].as_str().expect("message_key");
        let params: BTreeMap<String, String> =
            serde_json::from_value(finding["params"].clone()).expect("params");
        for lang in [Lang::En, Lang::Ko] {
            let mut asked = catalog_variables(lang, key);
            // A reason that the message has no place for gets its own line.
            let has_place = asked.remove("detail");
            assert!(!has_place || finding["detail"].is_object(), "{key}");
            assert_eq!(
                params.keys().collect::<Vec<_>>(),
                asked.iter().collect::<Vec<_>>(),
                "{key}"
            );
            assert_reason_fits(lang, &finding["detail"]);
        }
    }
}

/// Nothing prints the inner reason of a reason unless its text asks for it.
fn assert_reason_fits(lang: Lang, detail: &Value) {
    let Some(key) = detail["message_key"].as_str() else {
        assert!(detail.is_null(), "{detail}");
        return;
    };
    let given = detail["params"].as_object().into_iter().flatten();
    let mut given: BTreeSet<String> = given.map(|(name, _)| name.clone()).collect();
    if detail["detail"].is_object() {
        given.insert("detail".to_string());
    }
    assert_eq!(given, catalog_variables(lang, key), "{key}");
    assert_reason_fits(lang, &detail["detail"]);
}

pub struct TestRepo {
    dir: TempDir,
    home: TempDir,
}

impl TestRepo {
    /// `git init -b main` with one committed README.md.
    pub fn new() -> TestRepo {
        let repo = TestRepo {
            dir: tempfile::tempdir().expect("tempdir"),
            home: tempfile::tempdir().expect("tempdir"),
        };
        repo.git(&["init", "-q", "-b", "main"]);
        repo.write("README.md", b"test repo\n");
        repo.commit_all("init");
        repo
    }

    pub fn path(&self) -> &Path {
        self.dir.path()
    }

    pub fn write(&self, rel: &str, bytes: &[u8]) {
        let path = self.path().join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        std::fs::write(path, bytes).expect("write file");
    }

    pub fn remove(&self, rel: &str) {
        std::fs::remove_file(self.path().join(rel)).expect("remove file");
    }

    fn git_command(&self) -> Command {
        let mut cmd = Command::new("git");
        cmd.current_dir(self.path())
            .args([
                "-c",
                "user.name=rein-test",
                "-c",
                "user.email=test@example.invalid",
            ])
            .args(["-c", "commit.gpgsign=false", "-c", "core.autocrlf=false"])
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.path().join("gitconfig"))
            .env("HOME", self.home.path());
        cmd
    }

    /// Runs git in the repo and returns stdout; panics on failure.
    pub fn git(&self, args: &[&str]) -> String {
        let out = self.git_command().args(args).output().expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    /// Runs git where its hooks find the `rein` of this build, or no `rein`.
    pub fn git_with_hooks(&self, args: &[&str], has_rein: bool) -> Output {
        let mut cmd = self.git_command();
        cmd.args(args)
            .env("PATH", path_env(has_rein))
            .env_remove("CI")
            .env("REIN_LANG", "en");
        cmd.output().expect("run git")
    }

    pub fn commit_all(&self, msg: &str) -> String {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-q", "--allow-empty", "-m", msg]);
        self.git(&["rev-parse", "HEAD"]).trim().to_string()
    }

    /// Runs the `rein` binary in the repo, outside CI, in English.
    pub fn rein(&self, args: &[&str]) -> Output {
        self.rein_with_env(args, &[])
    }

    pub fn rein_with_env(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        let mut cmd = self.rein_command(args);
        for (k, v) in env {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("run rein");
        assert_texts_fit(&out.stdout);
        out
    }

    /// The `rein` command with piped output, not yet started.
    pub fn rein_command(&self, args: &[&str]) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_rein"));
        cmd.current_dir(self.path())
            .args(args)
            .env_remove("CI")
            .env_remove("REIN_LANG")
            .env("REIN_LANG", "en")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_CONFIG_GLOBAL", self.home.path().join("gitconfig"))
            .env("HOME", self.home.path())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        cmd
    }

    /// Writes `contracts/<id>/` without committing it.
    pub fn write_contract(&self, id: &str, acceptance: &str) {
        let dir = format!("contracts/{id}");
        self.write(&format!("{dir}/acceptance.toml"), acceptance.as_bytes());
        self.write(&format!("{dir}/spec.md"), b"Test contract.\n");
    }

    /// Links a merged contract the way people do: an empty commit with a
    /// trailer. Leaves the worktree and the index alone.
    pub fn link_contract(&self, id: &str) {
        let message = format!("link\n\nRein-Contract: {id}");
        self.git(&["commit", "-q", "--allow-empty", "--only", "-m", &message]);
    }

    /// Writes rein.toml pinned to this build's exact version, then `body`,
    /// and a CODEOWNERS that gives every file an owner.
    pub fn write_rein_toml(&self, body: &str) {
        let text = format!("rein = \"={}\"\n{body}", env!("CARGO_PKG_VERSION"));
        self.write("rein.toml", text.as_bytes());
        self.write("CODEOWNERS", b"* @owner\n");
    }
}

/// PATH with the `rein` of this build, or without any `rein`.
pub fn path_env(has_rein: bool) -> String {
    let own = Path::new(env!("CARGO_BIN_EXE_rein")).parent().expect("bin");
    let path = std::env::var_os("PATH").expect("PATH");
    let is_rein = |dir: &PathBuf| ["rein", "rein.exe"].iter().any(|n| dir.join(n).is_file());
    let others = std::env::split_paths(&path).filter(|dir| has_rein || !is_rein(dir));
    let own = has_rein.then(|| own.to_path_buf()).into_iter();
    let path = std::env::join_paths(own.chain(others)).expect("PATH");
    path.into_string().expect("UTF-8")
}

/// Windows has another `bash`, which starts a Linux.
pub fn bash() -> PathBuf {
    if !cfg!(windows) {
        return "bash".into();
    }
    let out = Command::new("git").arg("--exec-path").output().unwrap();
    let folder = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    let mut above = folder.ancestors().map(|dir| dir.join("bin/bash.exe"));
    above.find(|file| file.is_file()).expect("Git Bash")
}

/// Path of the fake check tool, usable inside a TOML literal string ('...').
pub fn fake_tool() -> String {
    env!("CARGO_BIN_EXE_rein-fake-tool").replace('\\', "/")
}

pub fn rein_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A repository with one commit on `main`: the files of `fixtures/<name>`.
pub fn fixture(name: &str) -> TestRepo {
    let r = TestRepo::new();
    let from = rein_root().join("fixtures").join(name);
    let listed = Command::new("git")
        .current_dir(&from)
        .args(["ls-files", "-z", "--cached", "--others"])
        .arg("--exclude-standard")
        .output()
        .expect("run git");
    let listed = String::from_utf8(listed.stdout).expect("UTF-8");
    for path in listed.split('\0').filter(|p| !p.is_empty()) {
        r.write(path, &std::fs::read(from.join(path)).expect(path));
    }
    r.commit_all("start");
    r
}

/// Commits everything on a new branch, linked to the fixture's contract.
pub fn commit_work(r: &TestRepo) {
    r.git(&["switch", "-q", "-c", "work"]);
    r.commit_all("work\n\nRein-Contract: greeting");
}

pub fn json(out: &Output) -> serde_json::Value {
    let shown = String::from_utf8_lossy(&out.stderr);
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {shown}"))
}

/// The message keys of a verdict.
pub fn keys(verdict: &serde_json::Value) -> Vec<&str> {
    let findings = verdict["findings"].as_array().expect("findings");
    let keys = findings.iter().map(|f| f["message_key"].as_str());
    keys.map(|k| k.expect("a key")).collect()
}

/// Replaces the only `old` in a file.
pub fn edit(r: &TestRepo, path: &str, old: &str, new: &str) {
    let text = std::fs::read_to_string(r.path().join(path)).expect(path);
    assert_eq!(text.matches(old).count(), 1, "{old} in {path}");
    r.write(path, text.replace(old, new).as_bytes());
}
