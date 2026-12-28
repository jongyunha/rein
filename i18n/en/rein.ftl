## Core findings. Keep variables and keys identical to i18n/ko/rein.ftl.

cfg-missing = rein.toml not found at the repository root → run `rein init` or add rein.toml
cfg-invalid = rein.toml is invalid → { $detail }
cfg-no-required-check = Profile { $profile } has no always-required check → add a check without when_changed
cfg-version-unmet = This rein is { $current }, but rein.toml requires { $required } → install that version
cfg-version-inexact-ci = CI requires an exact rein version (for example "={ $current }"), but rein.toml says { $required }
rules-invalid = rules.md is invalid → { $detail }
rules-missing = rein.toml declares the prefix { $prefix } under `[rules]`, but there is no rules.md → add it, or take the prefix out
rules-unknown-check = Rule { $rule } in rules.md names the check { $check }, which rein.toml does not declare → correct the name, or write `review-only` if people look after it
rules-none = rein.toml declares the prefix { $prefix } under `[rules]`, but no heading in rules.md starts a rule with it → add one, correct the prefix or take it out
rules-check-not-named = Check { $check } reports under the rule { $rule }, which rules.md marks as `review-only` → name the check there, or take `rule` out of the check
rules-unlisted = Check { $check } reports under the rule { $rule }, which is not in rules.md → describe it there
git-not-found = git was not found on PATH
git-not-a-repo = Not inside a git repository
git-elsewhere = The push is from another repository than the one of this folder, which rein would judge: { $path } → go there and push without `--git-dir` and `GIT_DIR`
git-failed = git failed: { $command } → { $stderr }
git-dirty-commit-mode = Commit mode needs a clean worktree. Uncommitted paths:
    { $paths }
git-base-not-found = Base { $base } was not found → pass --base with an existing ref
git-no-merge-base = No merge-base between { $base } and HEAD{ $shallow ->
        [true] {" "}(shallow clone → `git fetch --unshallow`, or fetch-depth: 0 in GitHub Actions)
       *[other] {""}
    }
git-hidden-paths = git was told not to report edits of { $count } paths → undo with `git update-index --no-assume-unchanged --no-skip-worktree <path>`:
    { $paths }
run-tool-error = Check { $check } failed as a tool error (exit code { $exit_code })
run-spawn-failed = Check { $check } could not be started → { $detail }
run-stale-results-undeletable = Check { $check }: old result file could not be deleted → { $path } ({ $detail })
run-interrupted = Check { $check } was interrupted before it finished
run-output-unwritable = Cannot write the verdict record → { $path } ({ $detail })
run-undecided = Check { $check } says that it could not decide (exit code { $exit_code }) → its log says why
run-timeout = Check { $check } timed out after { $timeout }
run-results-missing = Check { $check } produced no result file → expected: { $path }
run-results-invalid = Check { $check } wrote an unreadable result file → { $path } ({ $detail })
run-zero-tests = Check { $check } executed zero tests
run-source-changed = Sources changed while verifying ({ $count } paths) → ignore generated files or stop editing during verify:
    { $paths }
run-program-not-found = Check { $check }: program not found → install it or correct rein.toml: { $program }
check-failed = Check { $check } failed (exit code { $exit_code })
check-failed-below = Check { $check } failed (exit code { $exit_code }), but none of its { $count } results reaches `fail_on` → fix them; if this exit code only means that there are results, add it to `pass` in the `exit` of this check, such as pass = [0, { $exit_code }]
markers-no-files = No file matches `test_files` under `[markers]` in rein.toml ({ $patterns }), so rein cannot look into the tests → correct the patterns in a pull request that only edits rein.toml
sarif-result = Check { $check } found a problem ({ $level })
sarif-more = Check { $check } found { $count } more problems than are listed here → see its result file
test-failed = Test failed in check { $check } → { $suite } :: { $name }
test-gone = Check { $check } runs { $count } fewer tests than the { $total } in the baseline → bring them back, or first merge a pull request that only adds a `[[waiver]]` to rein.toml, with rule = "CORE-TEST-002", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD" (UTC, the last day it holds) and approved_by. If they were already gone on the base branch, run `rein escapes --update-baseline` there and merge the file on its own. Gone:
    { $tests }
test-gone-chore = Check { $check } runs { $count } fewer tests, and a chore may lose none → bring them back, link a feature contract if this changes behavior, or first merge a pull request that only adds a `[[waiver]]` to rein.toml, with rule = "CORE-TEST-002", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD" (UTC, the last day it holds) and approved_by. If they were already gone on the base branch, run `rein escapes --update-baseline` there and merge the file on its own. Gone:
    { $tests }
test-skipped = Check { $check } newly skips { $count } tests → let them run, or first merge a pull request that only adds a `[[waiver]]` to rein.toml, with rule = "CORE-TEST-003", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD" (UTC, the last day it holds) and approved_by. Skipped:
    { $tests }
test-baseline-raised = This baseline accepts { $count } more skipped tests of check { $check } → a baseline only ever accepts fewer, so take them out of `skipped`; to skip them for a while, use a `[[waiver]]` in rein.toml:
    { $tests }
test-gone-unknown = { $count } tests of check { $check } are in the baseline of the base branch but did not run here. They were added after this branch split off, or deleted here, and rein cannot tell which → merge the base and verify again:
    { $tests }
escape-suppressed = Check { $check } newly suppresses { $count } results → fix them and take the suppressions out, or first merge a pull request that only adds a `[[waiver]]` to rein.toml, with rule = "CORE-ESC-001", check = "{ $check }", escapes, reason, expires = "YYYY-MM-DD" (UTC, the last day it holds) and approved_by. Suppressed:
    { $escapes }
escape-skip-marker = { $count } new markers in the source skip tests → let the tests run, or first merge a pull request that only adds a `[[waiver]]` to rein.toml, with rule = "CORE-ESC-002", escapes, reason, expires = "YYYY-MM-DD" (UTC, the last day it holds) and approved_by. Markers:
    { $escapes }
escape-baseline-raised = This baseline accepts { $count } more escapes of { $source } → a baseline only ever accepts fewer, so take them out; to allow them for a while, use a `[[waiver]]` in rein.toml:
    { $escapes }
waiver-expired = A waiver was valid until { $expires } ({ $rule }, check { $check }, approved by { $approved_by }) → in a pull request that only edits rein.toml, set a new date, or remove the waiver if nothing needs it any more; otherwise what it covers blocks the next change. It covers:
    { $covers }
con-no-contract = No contract covers this change ({ $count } paths) → create one with `rein contract new <id>`, or link a merged one with a `Rein-Contract: <id>` trailer in the last paragraph of a commit message:
    { $paths }
con-uncovered = { $count } paths are outside what the linked contracts cover ({ $contracts }) → link another contract, or widen `covers`; if that contract is merged already, widen it in a pull request of its own first:
    { $paths }
con-merged-mixed = This change edits merged contracts ({ $contracts }) together with { $count } other paths → put the contract edit in a pull request of its own; to revert a feature, keep its contract and link a new `chore` contract:
    { $paths }
con-empty-test = Test `{ $test }` is paired with { $contract } { $criterion } but asserts nothing → assert what the criterion says; if a helper does that, first merge a pull request that only adds its name to `assertion` under `[markers]` in rein.toml
con-invalid = Contract { $contract } is invalid → { $detail }
con-link-unknown = Trailer `Rein-Contract: { $contract }` names a contract that is not on the base branch → fix the name, or merge the contract first
con-link-closed = Trailer `Rein-Contract: { $contract }` names a closed contract → link an active one, or reopen it in a pull request of its own
con-criterion-open = No test that passed in this run is paired with { $contract } { $criterion } → put this in the test name: `{ $expected }`
con-criterion-short-id = Test `{ $test }` does not count for { $contract } { $criterion }: it does not name this contract → put this in the test name: `{ $expected }`
pol-mixed = This change edits the policy together with { $count } other paths, so it was judged by the policy of the base branch → put the policy edit in a pull request of its own. Policy files:
    { $policy }
    Other paths:
    { $paths }
pol-base-broken = The policy on the base branch ({ $base }) is broken; this change did not cause it → first merge a pull request that changes nothing but the policy files
pol-behind-base = The base branch has since changed { $count } policy files or files that people must review, and this change lacks that, so the merged result cannot be judged → merge the base branch first:
    { $paths }
pol-file-unreadable = Cannot read a policy file → { $file }: { $detail }
pol-baseline-shallow = { $file } is broken on the base branch, and this shallow clone does not have an earlier version to compare with → fetch with fetch-depth: 0
own-no-codeowners = The policy that judged this change has no CODEOWNERS, so nobody owns { $count } files that people must review → add one in a pull request that changes nothing but the policy; if the server cannot require reviews, set `server = false` under `[enforce]`:
    { $paths }
own-no-codeowners-yet = There is no CODEOWNERS, so nobody owns { $count } files that people must review → add one in this very change, which introduces rein.toml; if the server cannot require reviews, set `server = false` under `[enforce]`:
    { $paths }
own-unowned = { $file } names no owner for { $count } files that people must review → add one in a pull request that changes nothing but the policy; if the server cannot require reviews, set `server = false` under `[enforce]`:
    { $paths }
own-unowned-yet = { $file } names no owner for { $count } files that people must review → add one in this very change, which introduces rein.toml; if the server cannot require reviews, set `server = false` under `[enforce]`:
    { $paths }
own-codeowners-invalid = Cannot judge who owns what → { $file }: { $detail }
arg-contract-unknown = --contract { $contract }: no such contract on the base branch or in this change
arg-contract-closed = --contract { $contract }: this contract is closed
arg-contract-commit-mode = --contract works only in worktree mode → commit a `Rein-Contract: <id>` trailer instead
arg-all-not-merged = --all judges what is merged, and this commit is not in { $base } → judge the change without `--all`, or name the branch that has it with `--base`
arg-all-changed = --all judges what is merged, and { $count } paths here are not → commit or put them away, or judge the change without `--all`:
    { $paths }
arg-contract-id = "{ $contract }" is not a contract ID → use 1-64 of a-z, 0-9 and `-`, not starting with `-`
arg-contract-exists = contracts/{ $contract } already exists → edit it, or choose another ID
arg-unknown-rule = There is no rule { $rule } → `rein rules` lists those of rein and of this repository; a rule of a linter is explained by that tool
note-chore-contract = Linked as a chore: { $contract } (no acceptance criteria are required)
note-broad-covers = Contract { $contract } covers a whole top-level folder or more: { $pattern }
note-manual-criterion = Needs a person to confirm: { $contract } { $criterion }
note-empty-test-unsupported = rein.toml declares no `assertion` under `[markers]`, so nobody knows whether the paired tests assert anything → look at them in review
note-empty-test-unlocated = rein did not find these tests in `test_files`, so nobody knows whether they assert anything:
    { $tests }
note-empty-test-beside = These tests assert nothing. Their criteria count as covered only because of paired tests that rein did not find → look at them in review:
    { $tests }
note-bootstrap = The base branch has no rein.toml yet, so this change was judged by its own, without contracts → review rein.toml closely
note-policy-change = This change only edits the policy, so its new policy was checked but the declared checks did not run → to try them, run `rein verify dev`. Policy files:
    { $policy }
note-human-review = Needs a person's review ({ $count } files):
    { $paths }
note-not-enforced = rein.toml says that no server requires both this verdict and a review (`[enforce] server = false`) → look at both yourself before a merge
note-tests-gone = Needs human review: { $count } tests of check { $check } are gone → see whether each was renamed or deleted; once this is merged, run `rein escapes --update-baseline` on the base branch:
    { $tests }
note-tests-behind = Needs human review: { $count } tests of check { $check } are in the baseline of the base branch but did not run here. They were added after this branch split off, or deleted here → merge the base to find out:
    { $tests }
note-check-gone = Needs human review: the baseline lists { $count } tests of { $check }, but rein.toml declares no such test check, so nothing notices if they disappear → restore the check, or run `rein escapes --update-baseline` on the base branch if it is gone for good
note-escape-source-gone = Needs human review: the baseline lists { $count } escapes of { $source }, but rein.toml no longer declares it, so new ones go unseen → restore it, or run `rein escapes --update-baseline` on the base branch if it is gone for good
note-no-baseline = Check { $check } has no test baseline, so nobody knows whether tests are gone or newly skipped (skipped now: { $skipped }) → run `rein escapes --update-baseline` on the base branch and merge the file in a pull request of its own
note-no-baseline-yet = Check { $check } has no test baseline, so nobody knows whether tests are gone or newly skipped (skipped now: { $skipped }) → run `rein escapes --update-baseline` on this branch and commit the file together with rein.toml
note-no-escape-baseline = There is no escape baseline for { $source }, so new escapes go unseen → run `rein escapes --update-baseline` on the base branch and merge the file in a pull request of its own
note-no-escape-baseline-yet = There is no escape baseline for { $source }, so new escapes go unseen → run `rein escapes --update-baseline` on this branch and commit the file together with rein.toml
note-baseline-old = { $count } tests of check { $check } are not in the baseline, so losing them later would go unseen → once this is merged, run `rein escapes --update-baseline` on the base branch and merge the file in a pull request of its own
note-baseline-old-yet = { $count } tests of check { $check } are not in the baseline, so losing them later would go unseen → run `rein escapes --update-baseline` on this branch and commit the file together with rein.toml
note-baseline-change = Needs human review: the baseline of check { $check } drops { $dropped } tests and accepts { $skipped } skipped ones that no earlier baseline has:
    { $tests }
note-escape-baseline-new = Needs human review: the first baseline of { $source } accepts { $count } escapes:
    { $escapes }
note-escape-baseline-renamed = Needs human review: the first baseline of { $source } accepts { $count } escapes, and this change also removes a baseline ({ $gone }). If that is the same check under a new ID, nothing compared the two → compare them:
    { $escapes }
note-escape-baseline-gone = Needs human review: this change removes the escape baseline of { $source }, so new escapes go unseen, and the next baseline accepts whatever is there by then
note-debt = Check { $check } skips { $count } tests that the baseline accepts → see `rein escapes`
note-waived = Waiver until { $expires } ({ $rule }, check { $check }, approved by { $approved_by }): { $reason }
    { $covers }
note-sarif-below = Check { $check } has { $count } results below `fail_on`, which do not count
note-suppression-unsupported = The result file of check { $check } does not say which results are suppressed, so new suppressions go unseen
note-skip-marker-unsupported = rein.toml declares no `skip` under `[markers]`, so tests that are switched off in the source without showing up as skipped go unseen
note-escape-edited = Needs human review: { $count } accepted escapes of { $source } were edited or moved to another file:
    { $escapes }
note-nothing-changed = Nothing differs from { $base }, so there was no change to judge → if you committed on the branch that rein compares with, name an older commit with `--base`; to run every check on what is merged, use `--all`
note-whole-tree = This judged commit { $commit } as a whole, and no change → it says nothing about contracts
arg-baseline-not-at-base = The code differs from the base branch ({ $count } paths), and a baseline must only list tests that are merged → switch to the up-to-date base branch and try again:
    { $paths }
arg-baseline-check-failed = Check { $check } did not pass, so the baseline was not changed
arg-baseline-ignored = git ignores { $path }, so nobody else would get the baseline → take it out of .gitignore; only .rein/out/ should be ignored
arg-baseline-interrupted = Interrupted; { $path } was not changed
arg-baseline-unwritable = Cannot write { $path } → { $detail }{ $count ->
        [0] {""}
       *[other] {" "}({ $replaced } was replaced already → fix the cause and run this again, or undo that with git)
    }
arg-baseline-no-tests = rein.toml declares no check with kind = "test" or `results.sarif` and no `skip` under `[markers]`, so there is no baseline to write
redteam-none = There is no red team case → describe a change that must be blocked in redteam/<name>/case.patch and redteam/<name>/expect.toml, and commit both
redteam-unknown = There is no red team case { $name } in the last commit
redteam-uncommitted = Cases run on the last commit, and these files differ from it → commit them first:
    { $paths }
redteam-invalid = The red team case { $name } is not usable → { $detail }
redteam-patch = The patch of the red team case { $name } does not apply to the last commit → write it again: { $detail }
redteam-already = The red team case { $name } proves nothing: without its patch the same rules block already ({ $rules }) → make the repository pass first, or expect another rule
redteam-no-verdict = `rein verify` gave no verdict on the red team case { $name } → { $detail }
redteam-interrupted = Interrupted; the remaining red team cases did not run
redteam-leftover = Cannot delete the temporary folder { $path } → delete it yourself: { $detail }
start-answer-missing = Nothing was written, because nobody is there to ask → give the answers as options: { $options }
start-answer-none = Nothing was written, because nobody is there to ask → give `--test` with `--test-results`, or `--lint`, or all three. Also give `--human` for the files that decide what these check, and `--owner` for whoever reviews the policy. Ask a person if you do not know
start-no-check = At least one check is needed, and there are no tests → name a command that lints the code, or press Ctrl-C and start again
start-no-commit = This repository has no commit yet, and a baseline is measured against one → commit what is there
start-command-empty = No command: { $option }
start-command-quote = A quote is never closed in this command: { $command }
start-command-shell = This command needs a shell because of `{ $char }`: { $command } → rein starts programs without one. Put the command into a script of the repository and name the script, or put the text into single quotes if it is meant literally
start-results = Cannot tell the format of the results from this name: { $path } → name a JUnit file (.xml) or a file in the format of `rein schema test-results` (.json)
start-results-taken = Each run deletes its old results first, and this file is there but holds none: { $path } → name another file, or move this one away
start-results-tracked = Each run writes its results anew, but git tracks { $path } → name another file, or run `git rm --cached` on this one and commit that
start-not-ignored = git does not ignore { $path }, whatever .gitignore at the root says → look for a line with `!` in a .gitignore; until then each run of the tests looks like a change
start-file-ignored = git ignores { $path }, so nobody else would get it → take it out of .gitignore
start-baseline-incomplete = There is a baseline, but it knows nothing about { $checks } → run `rein escapes --update-baseline`
start-owner = CODEOWNERS cannot name this owner: { $owner } → write @account, @organization/team or an email address
start-enforce-owner = Nothing was written: the ruleset asks for the review of an owner, and there is no CODEOWNERS that names one → add `--owner @account`, or `--no-owner-review` if you are the only one here
start-hook-foreign = Another hook or a hook manager is in charge of this: { $path } → make this the first command before a push, directly below `#!/bin/sh`: { $line }. With a hook manager, write it in the settings of the manager and not in a file that it generates
start-hooks-off = git runs no hooks here, because `core.hooksPath` is empty → find the setting with `git config --show-origin core.hooksPath` and remove it with `git config --unset core.hooksPath`, with `--global` if it is in your own settings
start-hook-disabled = This hook would call rein, but git skips it, because it may not be executed: { $path } → run `chmod +x` on it
start-hook-no-base = The hook compares with origin/HEAD, main or master, and none of them is here → fetch the main branch: `git remote set-branches --add origin <branch>`, `git fetch`, then `git remote set-head origin --auto`
start-unwritable = Cannot write { $path } → { $detail }
init-comment-recipes = Examples for some tools:
    https://github.com/jongyunha/rein/tree/main/docs/en/recipes
init-comment-version = CI accepts only an exact version.
init-comment-human = People review these, besides those that rein always includes. Name the settings
    of your test runner and linter, and the scripts that a check calls.
init-comment-server = You state this; rein does not check it. true: the server refuses to merge
    without a verdict and a review. While it is false, every verdict says that
    nothing enforces it.
init-comment-exit = Any exit code but 0 means that a test failed. If your tool has other codes
    for its own errors, say so: exit = { "{" } pass = [0], fail = [1], error = [2] { "}" }
init-comment-secrets = rein does not look for secrets. A tool that writes SARIF can, for example:
note-version-range = rein.toml pins a version range ({ $required }); CI will require an exact version

## Human rendering.

redteam-is-blocked = BLOCKED      { $name }
redteam-gets-through = NOT BLOCKED  { $name }: expected { $expected }, got { $got }
verdict-0 = pass
verdict-1 = violation
verdict-2 = tool error
verdict-3 = undecidable
verdict-dev = no verdict (dev only shows findings)
status-pass = PASS
status-fail = FAIL
status-error = ERROR
status-skipped = SKIPPED
status-timeout = TIMEOUT
criterion-passed = PASS
criterion-failed = FAIL
criterion-open = OPEN
criterion-manual = MANUAL
criterion-unknown = UNKNOWN
link-new = new
link-trailer = trailer
link-flag = --contract
skip-reason-not-changed = not changed
header-run = rein verify { $profile }  run { $run_id }  mode={ $mode }  base={ $base } (merge-base { $merge_base })  rein={ $version }
warn-unsupported-lang = warning: unsupported language "{ $lang }", using English
tests-count = { $count ->
        [one] { $count } test
       *[other] { $count } tests
    }
render-unreadable = Cannot read { $path } → { $detail }
render-unknown-schema = { $path } uses summary schema version { $version }, which this rein cannot read → use a matching rein version

## `rein contract`.

contract-created = Fill in `covers`, the criteria and spec.md, then see `rein contract status`
contract-write-failed = Cannot write { $path } → { $detail }
contract-spec-template =
    # { $contract }

    <!--
    Below this comment, say what changes, for whom and why. Then fill in
    `covers` and the criteria in acceptance.toml.

    Look for a weak contract: what could a lazy implementation return and
    still satisfy it?
    -->
contract-status-none = No contract is linked to this change
contract-status-evidence = Criteria as of run { $run_id } ({ $profile }); nothing has changed since
contract-status-no-evidence = No recorded run is about the files as they are now → run `rein verify fast`

## `rein escapes`.

escape-accepted = ACCEPTED
escape-waived = WAIVED
escape-new = NEW
escapes-none = Nothing was skipped or suppressed
escapes-unmeasured = These were not measured in that run, so what was skipped or suppressed there is unknown: { $checks } → `rein verify full` runs the checks of the profile `full`; one with `when_changed` only runs if its files changed; `[markers]` needs files that match `test_files`
escapes-run-failed = The last run on these files ended with a tool error, so what was skipped or suppressed is unknown → see why with `rein render .rein/out/summary.json`, fix it and run `rein verify fast`
markers-undeclared = rein.toml has no `[markers]`, so there is no pattern to try
markers-group = [[markers]] #{ $number }
markers-pattern = { $kind } { $pattern } (lines: { $count })
markers-searched = Searched { $count } files that match `test_files`, by rein.toml as it is here; this judges nothing
escapes-evidence = As of run { $run_id } ({ $profile }); nothing has changed since
baseline-updated = Test baseline of { $source }: { $added } tests added, { $dropped } dropped
baseline-updated-escapes = Escape baseline of { $source }: { $added } added, { $dropped } dropped
baseline-refused = Skipped tests that were not accepted ({ $count }); each needs a `[[waiver]]`, or has to run:
baseline-refused-escapes = Not accepted ({ $count }); each needs a `[[waiver]]`, or has to go:
baseline-next = Merge what changed in a pull request of its own: { $paths }
baseline-next-yet = Commit what changed together with rein.toml: { $paths }

## `rein rules`.

effect-0 = note
effect-1 = blocks (1)
effect-2 = error (2)
effect-3 = undecidable (3)
rules-effect = Effect: { $effect }
rules-why = Why: { $text }
rules-fix = Fix: { $text }
rules-check = Check: { $check }
rules-review-only = Check: none, people look after it in review
rules-docs = More: { $docs }

## `rein init`.

ask-test = Which command runs the tests? Leave it empty if there are none.
    One command without a shell, such as: sh tools/test.sh
ask-test-results = Which file does it write the results to, seen from the top of the repository?
    JUnit XML (.xml), or the format of `rein schema test-results` (.json).
ask-lint = Which command lints the code? Leave it empty if there is none.
    Any exit code but 0 blocks a change, so it has to pass now.
ask-human = Which files decide what these commands check: their settings, the scripts they call?
    People review every change to them. Separate them with commas; `**` stands for any folders.
    Leave it empty if there are none.
ask-owner = Who reviews changes to the policy? An @account or an @organization/team.
    CODEOWNERS will name them for every file. Leave it empty if the server cannot require
    reviews; each verdict then says that nothing enforces it.
doctor-ok = ok
doctor-advice = advice
doctor-problem = PROBLEM
doctor-version = rein { $version } is what rein.toml asks for
doctor-policy = The policy fits together
doctor-program = `{ $program }` is { $path }
doctor-program-no-interpreter = The first line of { $path } asks for a program that is not here: { $interpreter } → install it or correct that line. If the file has Windows line endings, save it with LF
doctor-program-not-executable = This program may not be executed: { $path } → run `chmod +x` on it, or correct rein.toml
doctor-on = {" "}in the policy of { $base }
doctor-base = Changes are compared with { $base }
doctor-base-none = There is no branch to compare with: neither origin/HEAD, main nor master → fetch the main branch: `git remote set-branches --add origin <branch>`, `git fetch`, then `git remote set-head origin --auto`. Without a remote, name the branch with `--base`, here and for `rein verify`
doctor-base-unknown = There is no such base: { $base } → name a branch that `git branch --all` lists
doctor-no-commit = This repository has no commit yet, so there is nothing to compare → commit what is there
doctor-results = git ignores what the checks write
doctor-results-seen = git sees what a check writes, so each run would look like a change → put this line into .gitignore: { $line }
doctor-baseline = The baselines know every check that needs one
doctor-baseline-incomplete = No baseline knows { $checks }, so a test that disappears there may go unnoticed → run `rein escapes --update-baseline` where the code equals the base branch
doctor-hook = `git push` asks rein first: { $path }
doctor-hook-none = `git push` does not ask rein first → run `rein setup`
doctor-hook-other = Another hook or a hook manager is in charge of { $path }, and rein cannot see whether it asks rein → make this the first command before a push, directly below `#!/bin/sh`: { $line }. With a hook manager, write it in the settings of the manager and not in a file that it generates
doctor-end-0 = Nothing keeps rein from working here
doctor-end-1 = rein does not work here yet → settle each PROBLEM above
setup-created = Created { $path }: from now on `git push` runs `rein verify fast` on your commits first, and stops if it does not pass. Everybody sets this up once per clone
setup-kept = The pre-push hook calls rein already: { $path }
setup-not-on-path = There is no `rein` on PATH, so every push would fail → put it there
setup-other-on-path = Git hooks start another file than this rein, because it comes first on PATH: { $path } → if that is not rein but another program of this name, put the folder of rein before it, or nothing judges what you push
hook-not-judged = rein: not judged, because it is not what you have checked out: { $refs }
hook-only-head = rein: HEAD is judged, whatever is pushed
hook-nothing-to-compare = rein: the remote has no branch yet that is known here, so there is nothing to compare with. Only the checks say something
init-measuring = Running the checks once for the first baseline ...
init-agents = AGENTS.md was already there and does not mention `rein verify` → add this to it:
init-created = Created: { $paths }
init-changed = Added lines to: { $paths }
init-kept = Already there, not changed: { $paths }
init-unused = These options changed nothing, because the file they belong to was already there: { $options } → edit rein.toml or CODEOWNERS yourself
init-claude = If you use Claude Code: it reads CLAUDE.md → put the line `@AGENTS.md` into that file
init-server-on = rein.toml says `server = true`, but rein did not set up the server → in its branch rules, require the check that runs `rein verify full` and a review from code owners. Until that is done, write `server = false`
init-server-off = No owner was given, so rein.toml says `server = false`: nothing stops a merge without a verdict
init-base = The base was only found through `--base { $base }` → use the same option with `rein verify`, also in AGENTS.md. In a clone, `git remote set-head origin --auto` makes it unnecessary
init-settle = The files are written, but the policy does not hold yet → settle the above, see that `rein check self` ends in 0, then commit all of it together
init-owner-late = CODEOWNERS is there now, but rein.toml still says `server = false` → set it to `true` once the server requires the verdict and a review
init-enforce = Nothing on GitHub was changed → install in { $workflow } what your checks need, merge these files, and then import { $ruleset }: Settings → Rules → Rulesets → New ruleset → Import a ruleset. For a private repository GitHub asks for a paid plan
init-enforce-review = GitHub lets nobody approve their own pull request → let agents open theirs with an account of their own. If only one account works here, nothing could be merged: delete the ruleset file and run this with `--no-owner-review`
init-enforce-alone = The ruleset requires a verdict and no review: a change to the policy itself can be merged without anybody having looked at it
init-enforce-alone-state = Leave `server = false` in rein.toml: `true` promises a review as well, and rein would ask for its CODEOWNERS
init-enforce-alone-stated = rein.toml says `server = true`, which promises a review as well → write `server = false`
init-enforce-other = { $ruleset } was there already and differs from the one that these options stand for → delete it and call this again, or read what it requires before you import it
init-enforce-stated = rein.toml says `server = true`, which becomes true with that import. Write `server = false` if you do not import the ruleset
init-enforce-state = rein.toml says `server = false` → set it to `true` after the import, in a pull request of its own
init-again = Not finished yet → settle the above and run `{ $command }` again. It asks nothing and keeps what is there: correct a wrong command in rein.toml
init-next = Next: read these files and commit them together, in a pull request of their own if you like. `rein verify dev` runs the checks whenever you want.
    Everybody can run `rein setup` once per clone, so that a push is judged first. If rein does not run somewhere, `rein doctor` says why.
    How to write the first contract: https://github.com/jongyunha/rein/blob/main/docs/en/contracts.md
init-next-policy = Next: read these files, and merge the policy alone, before the rest: { $paths }
init-next-rest = These need a contract, since rein.toml is merged already → create one with `rein contract new server --chore` and list them in its `covers`: { $paths }

# Why something is wrong. Stands for $detail in the messages above and in
# others of this part.
why-raw = { $text }
why-named = { $name }: { $detail }
why-line = line { $line }: { $detail }
why-check = check "{ $check }": { $detail }
why-waiver = [[waiver]] { $number }: { $detail }
why-pattern = pattern "{ $pattern }": { $detail }
why-results = results "{ $path }": { $detail }
why-version = rein = "{ $version }": { $detail }
why-format = expected format { $expected }, found { $found }
why-empty = it is empty
why-list-empty = { $name } must not be empty
why-character = `{ $character }` is not supported
why-slashes = it must not start or end with `/` or contain `//`
why-dots = `.` and `..` are not supported
why-double-star = `**` must be a whole path segment
why-white-space = it has white space other than spaces and tabs
why-segments = it has an empty, `.` or `..` segment
why-matches-all = `{ $pattern }` matches an empty line, and so every line
why-comment = `{ $comment }` must be what starts a line comment, at most { $max } characters such as `//`, or both ends of a block comment with `…` between them, such as `/*…*/`
why-check-twice = there are two checks with the id "{ $check }"
why-check-id = check id "{ $check }" must look like <scope>:<name> (lowercase letters, digits, '-')
why-program-empty = program is empty
why-cwd-outside = cwd "{ $cwd }" must be a relative path inside the repository
why-no-cwd = the folder in cwd does not exist: { $cwd }
why-rule-id = rule "{ $rule }" must look like AREA-KIND-001
why-placeholder = unknown placeholder { $name }
why-test-needs-results = kind = "test" requires results = {"{"} junit = "..." {"}"} or {"{"} test_results = "..." {"}"}
why-sarif-needs-results = sarif needs results = {"{"} sarif = "..." {"}"}
why-results-need-sarif = results.sarif needs sarif = {"{"} rule_prefix = "...", fail_on = ["error"] {"}"}
why-results-both = results names junit or test_results, not both
why-results-none = results names at least one of junit, test_results, sarif
why-results-outside = results "{ $path }" must name a file inside the repository
why-results-git = results "{ $path }" must not point into .git
why-exit-twice = exit code { $code } appears in more than one list
why-timeout = timeout "{ $timeout }" must be <number>s|m|h, at most 24h
why-sarif-prefix = sarif.rule_prefix "{ $prefix }" must be capital letters and digits, and not CORE or REIN
why-fail-on = sarif.fail_on must name at least one of note, warning, error
why-markers-empty = Declare at least one [[markers]] table or omit markers
why-markers-no-files = [markers] test_files must name at least one pattern
why-markers-nothing = [markers] needs assertion, skip or both
why-prefix-shape = [rules] prefix "{ $prefix }" must be 2 to 10 uppercase letters and digits, starting with a letter
why-prefix-core = [rules] prefix "CORE" is for the rules of rein itself
why-prefix-taken = [rules] prefix "{ $prefix }" is the rule_prefix of check "{ $check }" already
why-waiver-rule = rule "{ $rule }" cannot be waived; these can: { $known }
why-waiver-other = { $rule } takes { $name }, not { $other }
why-waiver-no-check = { $rule } takes no check
why-waiver-sarif = check "{ $check }" is not a declared check with results.sarif
why-waiver-test = check "{ $check }" is not a declared check of kind = "test"
why-waiver-names = { $name } must name at least one, and none may be empty
why-waiver-quotes = { $name } must be written the way rein prints them, in single quotes: a line break in a name is printed as \n
why-waiver-id = "{ $id }" must be a full ID as rein prints it, { $shape }; there are no patterns
why-expires = expires "{ $date }" must be a date like 2027-01-31
why-run-and-skipped = check `{ $check }` lists `{ $test }` as run and as skipped
why-not-an-escape = `{ $escape }` is not an escape as rein prints it
why-test-without-name = a test of suite "{ $suite }" has no name
why-sarif-version = expected SARIF version { $expected }, found { $found }
why-sarif-no-runs = it has no runs, so nothing was analyzed
why-sarif-failed = the tool says that it failed (executionSuccessful = false)
why-sarif-tool-error = the tool reports an error of its own, so results may be missing
why-sarif-external = its results are in other files, which rein does not read
why-sarif-no-results = a run has no results, so the analysis did not finish
why-sarif-no-rule = a result does not name its rule
why-junit-doctype = DOCTYPE is not allowed
why-junit-unclosed = it ends before all elements are closed
why-junit-end-tag = it closes an element that is not open
why-junit-no-suite = there is no testsuites or testsuite element
why-junit-two-roots = there is more than one root element
why-junit-root = the root element is { $name }, not a test suite
why-junit-no-name = there is a testcase without a name
why-junit-counts = suite "{ $suite }" counts failures but lists no failing test
why-junit-text = there is text outside the root element
why-codeowners-size = it has 3 MB or more, which GitHub does not read
why-owner = "{ $owner }" is not @user, @org/team or an email
why-contract-id = folder name "{ $name }" must be 1-64 of a-z, 0-9 and `-`, not starting with `-`
why-covers-empty = covers needs at least one pattern
why-spec-empty = spec.md: describe the change below the title
why-no-criterion = a feature needs at least one [[criterion]]
why-criterion-id = criterion id "{ $criterion }" must look like AC-001
why-criterion-text = the text of criterion { $criterion } is empty
why-criterion-twice = criterion id "{ $criterion }" is used twice (case, `-` and `_` do not matter)
why-not-a-contract = it is not a contract folder with acceptance.toml and spec.md
why-missing = it is missing or ignored by git
why-link = it is a symbolic link
why-never-closed = what starts here is never closed
why-closed-by-list = what starts here is in an item of a list, which ends on line { $end }: close it before, or indent that line
why-underlined = write this rule as "## { $heading }"
why-repo-rule-id = "{ $id }" must look like { $example }
why-no-title = { $id } has no title after its ID
why-unknown-field = { $id } has the unknown field "{ $name }"; these exist: { $known }
why-field-twice = { $id } has the field "{ $name }" twice
why-field-missing = { $id } needs `- { $name }: ...`
why-rule-twice = { $id } is on line { $first } already
why-not-a-file = it is not a regular file
why-not-a-folder = { $path } is not a folder
why-not-checked-out = it is left out of this sparse checkout
why-ignored = git ignores it
why-in-git = it is inside the git directory
why-tracked = git tracks it, so it is not a result file
why-no-result = it is no result of this check, so rein leaves it alone: { $detail }
why-no-file = { $path } is missing
why-case-link = { $path } is a link or a submodule
why-case-no-folder = `repo`: the last commit has no folder { $path }
why-case-exit = `exit` must be 1, 2 or 3: a case has to be blocked
why-case-rules = `rules` must name the rules that block
why-case-spelling = write { $written } as { $id }
why-case-note = { $id } is a note, which blocks nothing
why-case-contract = `contract` is not a contract ID
why-case-repo = `repo` must be a folder of this repository, such as fixtures/small
why-no-such-rule = there is no rule { $id }
why-not-a-rule-id = "{ $id }" is not a rule ID
