# Working in this repository

rein judges the work of coding agents by the exit code of `rein verify`. It is
one binary that knows no language and no tool. The worst defect it can have is a
`0` that should have been something else.

- `crates/rein-core` decides, `crates/rein-cli` talks to people. All texts are
  in `i18n/en` and `i18n/ko`; a change needs both. In Korean no particle may
  follow a variable.
- The design is `docs/design.md`. If the code
  has to differ from it, change both.
- Build rein first: `cargo build --bin rein`, then `target/debug/rein verify`.
  It runs the tests with `cargo-nextest`, which has to be installed.
- Every rule that blocks needs a case in `redteam/` or a test in
  `crates/rein-cli/tests/redteam.rs`.
- Comments and commit messages are in English. Code runs on Linux, macOS and
  Windows.

## The verdict

`rein verify` decides whether work is done. Nobody else does, and neither do
you. Run this before you say that you are finished:

```sh
rein verify fast --mode worktree
```

Only the exit code counts:

- `0`: it passes. Say what you checked, then stop.
- `1`: a rule is broken. Fix the change and run it again.
- `2`: the call or a tool is broken, so nothing was judged. `rein doctor` names
  what is missing on this computer.
- `3`: it cannot be decided, for example because no test ran.

If it is not `0`, read the reason. If your own change caused it, fix that. If
not, do not work around it: tell a person what rein said, and stop.

`rein rules <ID>` explains a rule that blocks you and how to fix it.

## Every change belongs to a contract

A contract says what has to be true, in `contracts/<id>/`. Before you write
code:

1. Look for one that covers the change. `rein contract status` shows what is
   linked now.
2. If there is one, link it. In the last paragraph of a commit message:
   `Rein-Contract: <id>`. Before the first commit, add `--contract <id>` to the
   command above.
3. If there is none, create one with `rein contract new <id>`, or with
   `rein contract new <id> --chore` for work that changes no behavior. Fill in
   `spec.md` and `covers`, and unless it is a `chore` also the criteria. A new
   contract needs no link.

Each criterion with `verify = "test"` needs a test that ran and passed. Its name
contains the contract and the criterion, such as `login-lockout::AC-001`. Case
does not matter, and `_` is the same as `-`. If a name cannot contain that, set
the property `rein-criterion` of the test in the JUnit file.

If you think that a contract is wrong, do not weaken it to pass. Say which
criterion stays open and why, and stop.

## See it fail first

A test that never failed proves nothing.

- If the contract has criteria, write the test before the code, and watch it fail
  for the reason you expect.
- When all is done, break that code on purpose and run `rein verify` again. The
  test of the criterion has to fail. Then put the code back and verify once
  more: only that last verdict counts.

## What not to do

- Do not skip, delete or empty a test to pass.
- Do not silence a linter to pass.
- Do not use `verify = "manual"`, a wider `covers` or another kind of contract to
  get past a block. Use `manual` only for what no test can check, and say so.
- Do not change `rein.toml`, `rules.md`, `CODEOWNERS` or `.rein/baseline/`
  together with code. They decide the verdict and go into a pull request of
  their own, which a person reviews.
- Do not add a `[[waiver]]` for yourself. Tell a person why one is needed.
- Do not edit files while `rein verify` runs.
