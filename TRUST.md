# What a verdict of rein is worth

A verdict is only as good as what it stands on. This page says what that is, and
what rein does not see. Read it before you rely on a `0`.

## Who it is for

rein stops an honest agent, or person, that makes mistakes. It does not stop
somebody who wants to deceive it.

## What it trusts

- git, and the history it holds.
- The branch rules of the server and the reviews that `CODEOWNERS` asks for.
  `server = true` in `rein.toml` says that both are there. It is the default, and
  rein cannot check it.
- The machine on which CI runs.
- The tools that `rein.toml` declares, and the result files they write.

Only the verdict of CI counts. The one on your own machine saves you a round
trip, also the one that `rein setup` puts before a push: anybody can skip it.

## What a reviewer has to look at

rein lists these, and lets them pass:

- A new contract in the same pull request as its code. Is it strict enough?
- Criteria with `verify = "manual"`.
- Changes to files that people own: `rein.toml`, `rules.md`, `CODEOWNERS`,
  `.rein/baseline/`, `contracts/`, `.github/`, `TRUST.md`, `.claude/`,
  `.codex/`, `.cursor/` and what `[ownership] human` names. `AGENTS.md` is not
  among them.
- A pull request that changes only the policy: `rein.toml`, `rules.md`,
  `CODEOWNERS` or a baseline. None of the checks run, so its `0` says nothing
  about the code.
- The change that brings the first `rein.toml`. It is judged by that one, without
  contracts.
- A pull request that removes a baseline or renames a check. All tests that are
  skipped at that moment are accepted.
- Tests that disappeared, if the baseline has them. A `feature` is blocked only
  when it loses at least 3 tests and 10% of the baseline, a `chore` when it
  loses one. New tests make up for lost ones.

## What it does not see

- Commits made on the branch itself that rein compares with, such as `main`
  without an `origin`. Nothing differs then: rein says so and ends in `0`.
- An assertion that says nothing, such as comparing a value with itself.
- Empty tests and new skip markers in the source, unless `rein.toml` declares
  `[markers]`. Even then it counts with patterns and does not understand the
  language.
- A last test that is empty while a function below it has an assertion.
- Skipped tests that a tool leaves out of its results. They look like tests that
  disappeared.
- Suppressed findings that a linter leaves out of its SARIF file, and rules that
  are turned off in the settings of a linter. List those settings in
  `[ownership] human`.
- A suppression that takes the place of another one of the same rule in the same
  file. It is shown as an edit.
- A script that a check calls and that got weaker. rein runs the script of the
  change. List such scripts in `[ownership] human`.

- The loss of a test that is merged but not in the baseline yet. After merging
  new tests, run `rein escapes --update-baseline` on the base branch and merge
  the file in a pull request of its own.
- Criteria of merged contracts that the change does not link. Only the baseline
  protects their tests.

## Holes outside of rein

- Without required checks on the server nothing stops a merge. With
  `server = false` in `rein.toml`, every verdict says so.
- A pull request can change the workflow that judges it. Only a review of
  `.github/`, or a workflow required by the server, prevents that.
- Whoever may push a branch can bring a workflow that sets `verdict` on the commit
  of another pull request. Give an agent a token that cannot write workflows, or
  let it work from a fork.
- Whoever may change the settings of the repository can switch the rules off.
  Give an agent no such account or token.
- Where no review of an owner is required, as after
  `rein init --enforce github --no-owner-review`, a change to the policy itself
  can be merged without anybody having looked at it.
- If an agent works with the account of a person, it can approve in the name of
  that person. Give it an account of its own.
- Forbidding an agent to edit a file does not stop a shell command from doing it.

## In this repository

- The ruleset requires the verdict, but not the review of an owner: one person
  works here, and GitHub lets nobody approve their own pull request. That is why
  `rein.toml` says `server = false`. A change to the policy, to `.github/` or to
  a contract can be merged without a second person having looked at it.
- rein judges its own changes with the binary built from the change. A change
  that makes rein too lenient can pass its own verdict. The red team cases and
  the table of release gates in `crates/rein-cli/tests/regress.rs` are there to
  catch that.
