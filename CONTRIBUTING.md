[한국어](CONTRIBUTING.ko.md)

# Contributing

Thank you for helping. Issues, pull requests, commit messages and comments in the
code are in English. What people read in rein itself is in English and Korean; if
you do not speak one of them, say so in the pull request and somebody helps.
Contracts may be in either language.

## Report a vulnerability

Do not open an issue for it. Use
[the private form](https://github.com/jongyunha/rein/security/advisories/new).
A way to get a `0` that should have been something else counts as one, unless
[TRUST.md](TRUST.md) already names it.

## Build and test

You need Rust with `rustup`, which picks the version in `rust-toolchain.toml`, and
`cargo-nextest`:

```sh
cargo build --bin rein
cargo nextest run --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

The tests start git and many small programs and take a few minutes.

## Change something

1. For more than a small fix, open an issue first.
2. Every change belongs to a contract, also here. [AGENTS.md](AGENTS.md) says how
   to work, for people as well as for agents, and [Contracts](docs/en/contracts.md)
   explains the idea.
3. Write the test first and see it fail. A rule that blocks also needs a case in
   `redteam/`.
4. Ask rein. It judges itself with the program that you just built:

```sh
target/debug/rein verify full
target/debug/rein redteam
```

rein knows no language and no tool, and it stays that way. An example for another
tool is welcome in `docs/en/recipes/` and `docs/ko/recipes/`.

## Raise the version

Repositories pin rein with `rein = "=…"`, and a pin only helps if two builds that
judge differently have different versions. Raise the version with each change that
a pinned repository would want to require: a new key, command or option, or another
verdict. It takes two pull requests, as a change is judged by the version that the
policy asks for:

1. The version in `Cargo.toml`, and with it `Cargo.lock`, `fixtures/`, `redteam/`
   and the pages. The tests name what is still missing. This can be the pull request
   of the change itself.
2. The version in `rein.toml`, and nothing else. Do it right after the first one is
   merged: until then rein refuses to judge any other change.

A person then tags the commit, which makes the draft of a release.

## Keep both languages together

Texts of the program are in `i18n/en` and `i18n/ko`. A test fails if one of them
lacks a text. Pages are in `docs/en` and `docs/ko`, or beside each other as
`README.md` and `README.ko.md`. They have the same headings and the same code.
When you have changed both:

```sh
cargo xtask docs --update
```

Name a new page once: `cargo xtask docs --update docs/en/new-page.md`. If an English
page is ahead of the Korean one, the check only warns, but no release goes out
until both fit.
