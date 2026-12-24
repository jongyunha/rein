# Rust with nextest

An example to copy, not a promise: rein knows nothing about nextest. CI judges a
small project with exactly this `rein.toml` on Linux, macOS and Windows.

## What you need

- `rein` ([Install](../../../README.md#install)), `cargo` and `cargo-nextest` on
  PATH.
- At least one commit on `main`, and tests that pass.
- `Cargo.lock` in git, and `/target/` in `.gitignore`. Otherwise the first run
  looks like a change.
- `.config/nextest.toml`, so that nextest writes its results to a file:

```toml
[profile.ci]
fail-fast = false

[profile.ci.junit]
path = "junit.xml"
```

## Start

Save the `rein.toml` below, then let rein create the rest. It keeps the file and
asks for nothing that is in it. Write your own account:

```sh
rein init --owner @you
```

The file says nothing about `[enforce]`, and that means: the server refuses to
merge without a verdict and a review. Until [GitHub](../github.md) is set up, add
that section with `server = false`.

Or let rein write a simple `rein.toml` as well. It does not know the exit codes
and skip markers of nextest then:

```sh
rein init --test "cargo nextest run --profile ci" --test-results target/nextest/ci/junit.xml --human .config/nextest.toml --owner @you
```

## The complete rein.toml

```toml
rein = "=0.1.1"
lang = "en"

[ownership]
human = [".config/nextest.toml"]

[[check]]
id = "rust:test"
program = "cargo"
args = ["nextest", "run", "--profile", "ci"]
kind = "test"
results = { junit = "target/nextest/ci/junit.xml" }
# 100: a test failed. Anything else is a build or tool error.
exit = { pass = [0], fail = [100], error = [] }
timeout = "10m"

[markers]
test_files = ["src/**/*.rs", "tests/**/*.rs"]
skip = ['#\[ignore\b', '#\[cfg_attr\(.*\bignore\b']
assertion = ['\bassert(_eq|_ne)?!', '\bpanic!']
comment = ["//", "/*…*/"]
```

## What to watch out for

- nextest leaves `#[ignore]` tests out of its results. Only `[markers]` sees
  them, so list every folder that holds tests in `test_files`.
- Exit code 100 means that a test failed. A build that fails ends in another
  code, and rein answers with 2: nothing was judged.
- Without any test nextest ends in 4, and rein in 2 as well.
- nextest does not run doc tests. They need a check of their own:
  `cargo test --doc`.
- In a workspace add `--workspace` to `args`, or tests of the other crates do
  not count.
- `.config/nextest.toml` decides which tests run. That is why people own it.
