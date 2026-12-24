[한국어](README.ko.md)

# rein

A coding agent says that it is done. rein checks whether it is.

rein is one program for the command line. It runs the checks of your repository,
compares the change with what was agreed on, and answers with an exit code. It
knows no language and no tool: it works with everything that can write its test
results as JUnit XML.

## What it stops

- A change that nobody agreed on. Every change belongs to a contract, a short
  file that says what has to be true.
- A criterion of that contract without a test that ran and passed just now.
- A test that is newly skipped, and a change that loses many tests.
- A lint result that is newly suppressed, if your linter writes SARIF.
- A change that edits its own rules. `rein.toml`, `rules.md`, CODEOWNERS and the
  baselines go into a pull request of their own. Changed settings of your tools
  are listed for the reviewer.
- A result that proves nothing: a file from an earlier run, no tests at all, a
  check that ran out of time.

| Exit code | Meaning |
|---|---|
| `0` | It passes |
| `1` | A rule is broken |
| `2` | The call or a tool is broken, so nothing was judged |
| `3` | It cannot be decided, for example because no test ran |

rein stops an honest agent that makes mistakes, and not one that wants to deceive
you. Read [what a verdict is worth](TRUST.md) before you rely on a `0`.

## Install

There is no release yet. Until v0.1.0 is out, only this works, with Rust:

```sh
cargo install --locked --git https://github.com/jongyunha/rein --bin rein rein-cli
```

Everything below, and the GitHub action, needs the release.

Linux and macOS:

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | sh
```

Windows, in PowerShell:

```powershell
irm https://github.com/jongyunha/rein/releases/latest/download/install.ps1 | iex
```

Or with Rust, from the source:

```sh
cargo install --locked --git https://github.com/jongyunha/rein --tag v0.1.0 --bin rein rein-cli
```

The scripts compare the download with its checksum, change no settings of your
shell, and say what to do if the folder is not on PATH. To also check who built
it, you need the [GitHub CLI](https://cli.github.com), signed in:

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | REIN_VERSION=0.1.0 REIN_SIGNATURE=required sh
```

`cargo install rein` installs another program of the same name.

## Start

In a git repository with at least one commit and tests that pass:

```sh
rein init
```

It asks which command runs your tests and where the results are, runs them once,
and writes `rein.toml` and a few files for agents and people. Read and commit
them. From then on:

```sh
git switch -c my-change
rein contract new my-change
rein verify full
```

The last command ends in `1`, because the contract is still empty.
[Getting started](docs/en/getting-started.md) goes on from here, with a small
example that takes ten minutes.

## Documents

- [Getting started](docs/en/getting-started.md): from nothing to the first `0`.
- [Contracts](docs/en/contracts.md): writing them, and when no criteria are
  needed.
- [Configuration](docs/en/configuration.md): every key of `rein.toml`.
- [GitHub](docs/en/github.md): no merge without a verdict.
- Examples for [Gradle](docs/en/recipes/gradle.md) (Kotest, JUnit),
  [nextest](docs/en/recipes/nextest.md) and [pytest](docs/en/recipes/pytest.md).
- [What a verdict is worth](TRUST.md), and what rein does not see.
- [Contributing](CONTRIBUTING.md), and where to report a vulnerability.

rein speaks English and Korean: `--lang ko`, `REIN_LANG=ko` or `lang = "ko"` in
`rein.toml`.

## License

[Apache-2.0](LICENSE)
