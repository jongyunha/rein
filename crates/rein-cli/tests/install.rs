//! The installation scripts, against releases made here.

mod common;

mod install {
    use std::path::{Path, PathBuf};
    use std::process::{Command, Output};

    use sha2::{Digest, Sha256};
    use tempfile::TempDir;

    use super::common::rein_root;
    use super::common::release::{EXE, archive_name, pack, this_build};
    #[cfg(unix)]
    use super::common::release::{tar_gz, zip};

    const VERSION: &str = env!("CARGO_PKG_VERSION");
    /// A folder that looks like the releases on GitHub, and a place to install
    /// to. The blank in its name is meant.
    struct Place {
        root: TempDir,
    }

    impl Place {
        fn new() -> Place {
            let root = tempfile::tempdir().unwrap();
            for folder in ["tmp", "home", "my bin", "work"] {
                std::fs::create_dir(root.path().join(folder)).unwrap();
            }
            Place { root }
        }

        fn path(&self, name: &str) -> PathBuf {
            self.root.path().join(name)
        }

        fn installed(&self) -> PathBuf {
            self.path("my bin").join(EXE)
        }

        fn write(&self, name: &str, bytes: &[u8]) {
            let path = self.path(name);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, bytes).unwrap();
        }

        /// Publishes `archive`, with a list that names `listed`.
        fn publish(&self, archive: &[u8], listed: &[u8]) {
            let sum = hex::encode(Sha256::digest(listed));
            let name = archive_name();
            let other = "0".repeat(64);
            let list = format!("{other}  rein-other.tar.gz\n{sum}  {name}\n{other}  x-{name}\n");
            self.publish_with(archive, list.as_bytes());
        }

        fn publish_with(&self, archive: &[u8], list: &[u8]) {
            for folder in [format!("download/v{VERSION}"), "latest/download".into()] {
                self.write(&format!("releases/{folder}/{}", archive_name()), archive);
                self.write(&format!("releases/{folder}/SHA256SUMS"), list);
            }
        }

        fn url(&self) -> String {
            let path = self.path("releases").to_str().unwrap().replace('\\', "/");
            format!("file:///{}", path.trim_start_matches('/'))
        }

        fn command(&self, script: &Path) -> Command {
            let mut command = if cfg!(windows) {
                let mut command = Command::new("powershell");
                command.args(["-NoProfile", "-ExecutionPolicy", "Bypass", "-File"]);
                command
            } else {
                Command::new("sh")
            };
            command
                .arg(script)
                .current_dir(self.path("work"))
                .env("HOME", self.path("home"))
                .env("REIN_BASE_URL", self.url())
                .env("REIN_INSTALL_DIR", self.path("my bin"))
                .env("REIN_VERSION", VERSION)
                .env_remove("REIN_SIGNATURE")
                .env("REIN_LANG", "en");
            for name in ["TMPDIR", "TMP", "TEMP"] {
                command.env(name, self.path("tmp"));
            }
            command
        }

        fn install(&self) -> Output {
            self.command(&script()).output().unwrap()
        }

        fn files(&self, folder: &str) -> Vec<String> {
            let entries = std::fs::read_dir(self.path(folder)).unwrap();
            let names = entries.map(|e| e.unwrap().file_name().into_string().unwrap());
            names.collect()
        }

        /// Nothing was installed over what was there, and nothing is left.
        fn assert_refused(&self, out: &Output, what: &str) {
            assert_eq!(out.status.code(), Some(1), "{what}: {}", said(out));
            assert!(!said(out).trim().is_empty(), "{what}");
            assert_eq!(self.files("my bin"), [EXE], "{what}");
            assert_eq!(std::fs::read(self.installed()).unwrap(), OLD, "{what}");
            assert!(self.files("work").is_empty(), "{what}");
            assert!(!self.has_leftovers(), "{what}: {:?}", self.files("tmp"));
        }

        /// PowerShell keeps files of its own there.
        fn has_leftovers(&self) -> bool {
            self.files("tmp").iter().any(|name| name.contains("rein"))
        }
    }

    const OLD: &[u8] = b"the old one";

    fn script() -> PathBuf {
        rein_root().join(if cfg!(windows) {
            "install.ps1"
        } else {
            "install.sh"
        })
    }

    fn said(out: &Output) -> String {
        let bytes = [out.stdout.as_slice(), &out.stderr].concat();
        String::from_utf8_lossy(&bytes).into_owned()
    }

    #[test]
    fn ac_067_a_release_is_installed() {
        let place = Place::new();
        let archive = pack(EXE, &this_build());
        place.publish(&archive, &archive);
        std::fs::write(place.installed(), OLD).unwrap();
        for version in [VERSION.to_string(), format!("v{VERSION}"), String::new()] {
            let mut command = place.command(&script());
            let out = command.env("REIN_VERSION", version).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{}", said(&out));
            let run = Command::new(place.installed())
                .arg("--version")
                .output()
                .unwrap();
            assert_eq!(said(&run).split_whitespace().nth(1), Some(VERSION));
            assert_eq!(place.files("my bin"), [EXE]);
            assert!(!place.has_leftovers());
            // It is not on PATH yet, and checksums are no signature.
            assert!(said(&out).contains("PATH"), "{}", said(&out));
            assert!(said(&out).contains("gh attestation verify"));
        }
    }

    #[test]
    fn ac_067_only_a_checked_file_is_installed() {
        let good = pack(EXE, &this_build());
        let place = Place::new();
        std::fs::write(place.installed(), OLD).unwrap();
        let refused = |what: &str| place.assert_refused(&place.install(), what);

        refused("no release");
        place.publish(&good, b"something else");
        refused("another sum");
        place.publish(&good[..good.len() / 2], &good);
        refused("half of the file");
        let page = b"<!DOCTYPE html><html><body>Sign in</body></html>";
        place.publish(page, &good);
        refused("a page instead of the file");
        place.publish_with(&good, page);
        refused("a page instead of the list");
        let sum = hex::encode(Sha256::digest(&good));
        place.publish_with(&good, format!("{sum}  rein-other.tar.gz\n").as_bytes());
        refused("a list without the file");
        place.publish_with(&good, format!("  {}\n", archive_name()).as_bytes());
        refused("a list without the sum");
        place.publish_with(&good, b"");
        refused("an empty list");

        // The sum is right, and the content is not.
        for (what, archive) in [
            ("no archive", b"text".to_vec()),
            ("no program", pack("other", b"x")),
            ("a broken program", pack(EXE, b"\x7fELF\x00")),
        ] {
            place.publish(&archive, &archive);
            refused(what);
        }
        place.publish(&good, &good);
        for version in ["9.9.9", "../0.1.0", "0.1.0 x", "v"] {
            let mut command = place.command(&script());
            let out = command.env("REIN_VERSION", version).output().unwrap();
            place.assert_refused(&out, version);
        }
        // Not a word that means less than whoever wrote it thought.
        for (wish, version) in [("yes", VERSION), ("Required", VERSION), ("required", "")] {
            let mut command = place.command(&script());
            command
                .env("REIN_SIGNATURE", wish)
                .env("REIN_VERSION", version);
            let out = command.output().unwrap();
            place.assert_refused(&out, wish);
            assert!(said(&out).contains("REIN_SIGNATURE"), "{}", said(&out));
        }
        // Nothing protects a checksum that comes over http.
        let mut command = place.command(&script());
        command.env("REIN_BASE_URL", "http://127.0.0.1:1/releases");
        let out = command.output().unwrap();
        place.assert_refused(&out, "http");
        assert!(said(&out).contains("https"), "{}", said(&out));
    }

    /// Whether Windows lets a running program be replaced depends on its version.
    #[cfg(windows)]
    #[test]
    fn ac_067_a_running_program_is_replaced_as_a_whole_or_not_at_all() {
        use std::process::Stdio;
        let place = Place::new();
        let archive = pack(EXE, &this_build());
        place.publish(&archive, &archive);
        // Any program that waits for its stdin.
        let system = std::env::var("SystemRoot").unwrap();
        let old = std::fs::read(format!("{system}\\System32\\sort.exe")).unwrap();
        std::fs::write(place.installed(), &old).unwrap();
        let mut running = Command::new(place.installed())
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let out = place.install();
        let is_running = running.try_wait().unwrap().is_none();
        running.kill().unwrap();
        running.wait().unwrap();
        assert!(is_running);
        let there = std::fs::read(place.installed()).unwrap();
        match out.status.code() {
            Some(0) => assert!(there == this_build(), "{}", said(&out)),
            Some(1) => assert!(there == old, "{}", said(&out)),
            code => panic!("{code:?}: {}", said(&out)),
        }
        // Windows may keep the old one under another name while it runs.
        let mut files = place.files("my bin");
        files.retain(|name| !name.starts_with("rein.exe~RF"));
        assert_eq!(files, [EXE], "{}", said(&out));
        let out = place.install();
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        assert_eq!(place.files("my bin"), [EXE], "{}", said(&out));
    }

    #[cfg(unix)]
    const PROGRAM: &str = concat!(
        "#!/bin/sh\n[ \"$1\" = --version ] && echo rein ",
        env!("CARGO_PKG_VERSION"),
        "\n"
    );

    #[cfg(unix)]
    fn program(place: &Place, name: &str, text: &str) {
        use std::os::unix::fs::PermissionsExt;
        place.write(name, text.as_bytes());
        std::fs::set_permissions(place.path(name), PermissionsExt::from_mode(0o755)).unwrap();
    }

    /// With programs of its own before the ones of the system.
    #[cfg(unix)]
    fn with_path(command: &mut Command, folders: &[PathBuf]) {
        let path = std::env::var_os("PATH").unwrap();
        let all = folders
            .iter()
            .cloned()
            .chain(std::env::split_paths(&path))
            .filter(|dir| folders.contains(dir) || !dir.join("rein").exists());
        command.env("PATH", std::env::join_paths(all).unwrap());
    }

    #[cfg(unix)]
    #[test]
    fn ac_067_the_program_has_to_be_the_version_asked_for() {
        let place = Place::new();
        std::fs::write(place.installed(), OLD).unwrap();
        for text in [
            "#!/bin/sh\necho rein 9.9.9\n",
            "#!/bin/sh\necho hello\n",
            &format!("#!/bin/sh\necho rein {VERSION}\nexit 3\n"),
        ] {
            let archive = pack(EXE, text.as_bytes());
            place.publish(&archive, &archive);
            place.assert_refused(&place.install(), text);
        }
        // A folder is there instead of a program.
        std::fs::remove_file(place.installed()).unwrap();
        std::fs::create_dir(place.installed()).unwrap();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        assert_eq!(place.install().status.code(), Some(1));
        assert!(place.files("my bin/rein").is_empty());
        assert_eq!(place.files("my bin"), [EXE]);
    }

    #[cfg(unix)]
    #[test]
    fn ac_067_each_system_gets_its_own_file() {
        for (system, cpu, target) in [
            ("Linux", "x86_64", "x86_64-unknown-linux-musl.tar.gz"),
            ("Linux", "aarch64", "aarch64-unknown-linux-musl.tar.gz"),
            ("Linux", "arm64", "aarch64-unknown-linux-musl.tar.gz"),
            ("Darwin", "arm64", "aarch64-apple-darwin.tar.gz"),
            (
                "MINGW64_NT-10.0-26100",
                "x86_64",
                "x86_64-pc-windows-msvc.zip",
            ),
            (
                "MINGW64_NT-10.0-26100-ARM64",
                "aarch64",
                "x86_64-pc-windows-msvc.zip",
            ),
        ] {
            let place = Place::new();
            let uname = format!("#!/bin/sh\n[ \"$1\" = -s ] && echo {system} || echo {cpu}\n");
            program(&place, "fake/uname", &uname);
            let (exe, archive) = if target.ends_with(".zip") {
                ("rein.exe", zip(&[("rein.exe", PROGRAM.as_bytes())]))
            } else {
                ("rein", tar_gz(&[("rein", PROGRAM.as_bytes())]))
            };
            let sum = hex::encode(Sha256::digest(&archive));
            let folder = format!("releases/download/v{VERSION}");
            place.write(&format!("{folder}/rein-{target}"), &archive);
            let list = format!("{sum}  rein-{target}\n");
            place.write(&format!("{folder}/SHA256SUMS"), list.as_bytes());
            // Git Bash may come without unzip, but Windows has a tar for zip files.
            program(&place, "fake/unzip", "#!/bin/sh\nexit 127\n");
            let tar = "#!/bin/sh\n[ \"$1 $3\" = '-xf -C' ] || exit 2\nPATH=/usr/bin:/bin\nexec unzip -q \"$2\" \"$5\" -d \"$4\"\n";
            program(&place, "windows/System32/tar.exe", tar);
            let mut command = place.command(&script());
            command.env("SYSTEMROOT", place.path("windows"));
            with_path(&mut command, &[place.path("fake")]);
            let out = command.output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{target}: {}", said(&out));
            assert_eq!(place.files("my bin"), [exe]);
        }
        for (system, cpu) in [
            ("Linux", "riscv64"),
            ("FreeBSD", "x86_64"),
            ("Linux", "i686"),
        ] {
            let place = Place::new();
            let uname = format!("#!/bin/sh\n[ \"$1\" = -s ] && echo {system} || echo {cpu}\n");
            program(&place, "fake/uname", &uname);
            for (lang, word) in [("en", "no build"), ("ko", "파일이 없음")] {
                let mut command = place.command(&script());
                with_path(&mut command, &[place.path("fake")]);
                let out = command.env("REIN_LANG", lang).output().unwrap();
                assert_eq!(out.status.code(), Some(1), "{}", said(&out));
                assert!(said(&out).contains("cargo install --locked --git"));
                assert!(said(&out).contains(word), "{}", said(&out));
                assert!(place.files("my bin").is_empty());
            }
        }
    }

    /// `curl … | sh` runs what has arrived when the connection breaks.
    #[cfg(unix)]
    #[test]
    fn ac_067_half_a_script_does_nothing() {
        let place = Place::new();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        let text = std::fs::read_to_string(script()).unwrap();
        let ends = text.match_indices('\n').map(|(at, _)| at + 1);
        let ends: Vec<usize> = ends.filter(|end| *end < text.len()).collect();
        assert!(ends.len() > 50);
        for end in ends {
            place.write("half.sh", &text.as_bytes()[..end]);
            let out = place.command(&place.path("half.sh")).output().unwrap();
            assert!(place.files("my bin").is_empty(), "{end}: {}", said(&out));
            assert!(place.files("tmp").is_empty(), "{end}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn another_rein_on_path_is_named() {
        let place = Place::new();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        let bin = place.path("my bin");
        program(&place, "other/rein", "#!/bin/sh\necho rein 0.1.0\n");
        let other = place.path("other/rein");
        let run = |folders: &[PathBuf]| {
            let mut command = place.command(&script());
            with_path(&mut command, folders);
            let out = command.output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{}", said(&out));
            said(&out)
        };
        let names_other = |said: &str| said.contains(other.to_str().unwrap());
        assert!(names_other(&run(&[place.path("other"), bin.clone()])));
        let fine = run(&[bin.clone(), place.path("other")]);
        assert!(!names_other(&fine) && !fine.contains("PATH"), "{fine}");
        let absent = run(&[]);
        assert!(absent.contains("export PATH="), "{absent}");
        // Its files are left alone.
        assert!(place.files("home").is_empty());
    }

    /// The lines to copy have to work as they are.
    #[cfg(unix)]
    #[test]
    fn the_line_for_path_can_be_pasted() {
        let place = Place::new();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        let mut command = place.command(&script());
        with_path(&mut command, &[]);
        command.env("REIN_INSTALL_DIR", "it's $HOME \"x\" `y`");
        let out = command.output().unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        let said_text = said(&out);
        let line = said_text.lines().find(|l| l.contains("export PATH="));
        let mut shell = Command::new("sh");
        shell.args(["-c", &format!("{}\nrein --version", line.unwrap())]);
        with_path(&mut shell, &[]);
        assert_eq!(said(&shell.output().unwrap()), format!("rein {VERSION}\n"));
    }

    /// Small systems have no `cmp`.
    #[cfg(unix)]
    #[test]
    fn the_new_rein_is_no_other_program() {
        let place = Place::new();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        std::fs::create_dir(place.path("few")).unwrap();
        let path = std::env::var_os("PATH").unwrap();
        for tool in [
            "sh",
            "uname",
            "mktemp",
            "curl",
            "awk",
            "sha256sum",
            "shasum",
            "perl",
            "tar",
            "gzip",
            "cp",
            "chmod",
            "mkdir",
            "mv",
            "rm",
            "sed",
            "sysctl",
        ] {
            let mut found = std::env::split_paths(&path).map(|dir| dir.join(tool));
            if let Some(found) = found.find(|file| file.is_file()) {
                std::os::unix::fs::symlink(found, place.path("few").join(tool)).unwrap();
            }
        }
        let mut command = place.command(&script());
        let folders = [place.path("few"), place.path("my bin")];
        let out = command
            .env("PATH", std::env::join_paths(folders).unwrap())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(0), "{}", said(&out));
        // Nor do they have `gh`.
        let signed = command.env("REIN_SIGNATURE", "required").output().unwrap();
        assert_eq!(signed.status.code(), Some(1), "{}", said(&signed));
        assert!(said(&signed).contains("gh is needed"), "{}", said(&signed));
        assert!(!said(&out).contains("cmp"), "{}", said(&out));
        assert!(!said(&out).contains("another program"), "{}", said(&out));
    }

    #[cfg(unix)]
    #[test]
    fn the_folder_may_be_new_or_relative() {
        let place = Place::new();
        let archive = pack(EXE, PROGRAM.as_bytes());
        place.publish(&archive, &archive);
        let run = |dir: &str| {
            let mut command = place.command(&script());
            let out = command.env("REIN_INSTALL_DIR", dir).output().unwrap();
            assert_eq!(out.status.code(), Some(0), "{dir}: {}", said(&out));
        };
        run("a/b");
        assert!(place.path("work/a/b/rein").is_file());
        run("-x");
        assert!(place.path("work/-x/rein").is_file());
        run("");
        assert!(place.path("home/.local/bin/rein").is_file());
    }
}
