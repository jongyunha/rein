## The core rules, explained. Three keys for each: what holds, why, and how to fix it.

rule-core-cfg-001-title = rein.toml is there, valid and declares a check that always runs
rule-core-cfg-001-why = Without a valid configuration nothing says what to check, and a typo must not weaken the verdict in silence.
rule-core-cfg-001-fix = Correct what the message names; each profile needs at least one check without `when_changed`.

rule-core-cfg-002-title = The rein that runs is the one that rein.toml asks for
rule-core-cfg-002-why = Two versions may judge the same change differently, so CI accepts only one exact version.
rule-core-cfg-002-fix = Install the version that `rein` in rein.toml names, or change it in a pull request that only edits the policy.

rule-core-cfg-003-title = rules.md is readable and fits rein.toml
rule-core-cfg-003-why = A rule that nothing checks, or a check whose rule nobody explains, only looks like protection.
rule-core-cfg-003-fix = Correct the entry in rules.md or the check in rein.toml, and look with `rein check self`.

rule-core-git-001-title = git works in this folder
rule-core-git-001-why = rein learns from git what has changed, so without it there is nothing to judge.
rule-core-git-001-fix = Install git, run rein inside a repository, or correct what git complains about.

rule-core-git-002-title = Commit mode judges a clean worktree
rule-core-git-002-why = The verdict is about the commit, and files that are not in it could change the outcome.
rule-core-git-002-fix = Commit, stash or ignore the listed files, or use `--mode worktree` while you are still working.

rule-core-git-003-title = The base branch and a common ancestor can be found
rule-core-git-003-why = A change is what differs from the base, so without one rein cannot tell what to judge.
rule-core-git-003-fix = Fetch the base branch or name it with `--base`; in CI, check out with the full history (fetch-depth: 0).

rule-core-git-004-title = git reports every edit
rule-core-git-004-why = A file that git was told to leave alone can be edited without anybody seeing it.
rule-core-git-004-fix = Undo the flags with `git update-index --no-assume-unchanged --no-skip-worktree <path>`.

rule-core-run-001-title = Every check can start, finish and leave its record
rule-core-run-001-why = A check that broke says nothing about the code, neither good nor bad.
rule-core-run-001-fix = Read the log of the check, repair the tool or its settings, and run again.

rule-core-run-002-title = Every check ends within its timeout
rule-core-run-002-why = rein stopped the check, so nobody knows how it would have ended.
rule-core-run-002-fix = Find out why it hangs or is slow; if it needs the time, raise `timeout` in rein.toml. Edit rein.toml in a pull request of its own and merge that first.

rule-core-run-003-title = Every check writes the results that it declares
rule-core-run-003-why = An exit code of 0 without readable results may mean that nothing was checked.
rule-core-run-003-fix = Make the tool write the declared file, or correct the path under `results` in rein.toml. Edit rein.toml in a pull request of its own and merge that first.

rule-core-run-004-title = A test check runs at least one test
rule-core-run-004-why = A run without any test passes whatever the code does.
rule-core-run-004-fix = Correct the filter, the path or the setup that makes the tool find no test.

rule-core-run-005-title = The sources stay the same during a verdict
rule-core-run-005-why = If files change meanwhile, no single state of the code was checked.
rule-core-run-005-fix = Do not edit during `rein verify`; have git ignore what the checks generate.

rule-core-run-006-title = The program of every check is installed
rule-core-run-006-why = A check that cannot start has checked nothing.
rule-core-run-006-fix = Install the program, put it on PATH, or correct `program` in rein.toml. Edit rein.toml in a pull request of its own and merge that first.

rule-core-run-007-title = The patterns in `test_files` match at least one file
rule-core-run-007-why = A typo there would switch off the search for skip markers and empty tests in silence.
rule-core-run-007-fix = Correct `test_files` under `[markers]` in a pull request that only edits rein.toml.

rule-core-run-008-title = Every check could decide
rule-core-run-008-why = The check ended with a code that `exit.undecided` in rein.toml lists: it says neither that the code is right nor that it is wrong.
rule-core-run-008-fix = Read the log of the check and bring back what it needs, such as a server, then run again. Do not change the code because of it.

rule-core-check-001-title = Every declared check passes
rule-core-check-001-why = The repository declared that a change must pass this check.
rule-core-check-001-fix = Read what the check said, below the finding or in its log, and correct the code.

rule-core-sarif-001-title = Linters find nothing at the levels in `fail_on`
rule-core-sarif-001-why = The repository declared that problems of this level must not be merged.
rule-core-sarif-001-fix = Correct the code where the finding points; the ID next to it is the rule of the tool.

rule-core-test-001-title = Every test passes
rule-core-test-001-why = A failing test shows that the code no longer does what somebody relied on.
rule-core-test-001-fix = Correct the code; change the test only if the behavior is meant to change.

rule-core-test-002-title = A change does not lose many tests
rule-core-test-002-why = Deleting tests is the easiest way to make them pass.
rule-core-test-002-fix = Bring them back, or first merge a waiver that names them; without a waiver, a chore may lose none.

rule-core-test-003-title = No test is newly skipped
rule-core-test-003-why = A skipped test looks like a pass but checks nothing.
rule-core-test-003-fix = Let the test run, or first merge a waiver with a reason and an end date.

rule-core-test-004-title = The test baseline never accepts more skipped tests
rule-core-test-004-why = A baseline is debt that gets paid off, not a list to add to.
rule-core-test-004-fix = Take the tests out of `skipped`; to skip one for a while, use a waiver.

rule-core-test-005-title = It is known where missing tests went
rule-core-test-005-why = The base learned of these tests later, so they are either deleted here or not here yet.
rule-core-test-005-fix = Merge the base branch and verify again.

rule-core-esc-001-title = No lint result is newly suppressed
rule-core-esc-001-why = A suppression comment makes the linter pass without a correction.
rule-core-esc-001-fix = Correct the code and take the suppression out, or first merge a waiver.

rule-core-esc-002-title = No marker that skips a test is new in the source
rule-core-esc-002-why = Some tools never report such a test, so its marker is the only trace.
rule-core-esc-002-fix = Take the marker out so that the test runs, or first merge a waiver.

rule-core-esc-003-title = The escape baseline never accepts more
rule-core-esc-003-why = A baseline is debt that gets paid off, not a list to add to.
rule-core-esc-003-fix = Take the new entries out; to allow one for a while, use a waiver.

rule-core-wvr-001-title = No waiver has expired
rule-core-wvr-001-why = A waiver without an end that counts would become permanent.
rule-core-wvr-001-fix = In a pull request that only edits the policy, set a new date or remove the waiver.

rule-core-con-001-title = Every changed file is covered by a linked contract
rule-core-con-001-why = A contract says what the change is for, so that others can tell whether it does that.
rule-core-con-001-fix = Create one with `rein contract new`, link a merged one with a trailer, or widen `covers`; if that contract is merged already, widen it in a pull request of its own first.

rule-core-con-002-title = A merged contract is edited in a pull request of its own
rule-core-con-002-why = Whoever may change the code and its criteria together can make anything pass.
rule-core-con-002-fix = Move the edit of the contract into a separate pull request and merge that first.

rule-core-con-003-title = A test for a criterion asserts something
rule-core-con-003-why = An empty test passes whether or not the criterion holds.
rule-core-con-003-fix = Assert what the criterion says. If a helper does it, declare its name in `assertion`, in a pull request of its own that is merged first.

rule-core-con-004-title = Every contract that counts can be read
rule-core-con-004-why = A contract that rein cannot read demands nothing.
rule-core-con-004-fix = Correct what the message names in acceptance.toml or spec.md.

rule-core-con-005-title = A trailer links an active contract of the base branch
rule-core-con-005-why = A wrong name would leave the change without anything to be measured by.
rule-core-con-005-fix = Correct the ID in `Rein-Contract:`, or merge or reopen the contract first.

rule-core-con-006-title = Every criterion that a test verifies has one that passed in this run
rule-core-con-006-why = Without such a test, nobody knows whether the change does what it promises.
rule-core-con-006-fix = Write the test and put the full ID, such as `login::AC-001`, in its name.

rule-core-pol-001-title = The policy is edited in a pull request of its own
rule-core-pol-001-why = A change must not loosen the rules that it is judged by.
rule-core-pol-001-fix = Move the policy files into a separate pull request and merge that first.

rule-core-pol-002-title = The policy on the base branch can be read
rule-core-pol-002-why = Every change is judged by it, so nothing can be judged while it is broken.
rule-core-pol-002-fix = Repair it in a pull request that changes nothing but the policy files.

rule-core-pol-003-title = A policy change contains the newest policy and human-reviewed files of the base
rule-core-pol-003-why = Two policy changes may each be fine and still break the policy together.
rule-core-pol-003-fix = Merge the base branch and verify again.

rule-core-pol-004-title = Policy files are regular files that can be read
rule-core-pol-004-why = A link, an ignored file or a broken baseline would not be the same for everybody.
rule-core-pol-004-fix = Make it a regular, tracked and valid file, or check it out; if history is missing, fetch it with fetch-depth: 0.

rule-core-own-001-title = Files that people must review have an owner
rule-core-own-001-why = The server asks for a review only where CODEOWNERS names somebody.
rule-core-own-001-fix = Name an owner in CODEOWNERS, in a pull request that only edits the policy, or in this one if it introduces rein; set `server = false` only if the server cannot require reviews.

rule-core-own-002-title = rein understands every line of CODEOWNERS
rule-core-own-002-why = The server skips a line that it does not understand, and the files lose their owner in silence.
rule-core-own-002-fix = Correct the line that the message names.

rule-core-arg-001-title = A command names something that it can use
rule-core-arg-001-why = rein does not guess what was meant.
rule-core-arg-001-fix = Correct the ID or the option that the message names.

rule-core-arg-002-title = A baseline is only written from a complete run on the base
rule-core-arg-002-why = A baseline from anywhere else could accept what nobody has merged.
rule-core-arg-002-fix = Correct what the message names, then run the command again on the up-to-date base branch, where every check has to pass.

rule-core-arg-003-title = A red team case can be run and proves something
rule-core-arg-003-why = A case that never ran, or that is blocked without its change, says nothing about the rules.
rule-core-arg-003-fix = Correct the case that the message names, commit it and run the command again.

rule-core-arg-004-title = `rein init` has every answer it needs and can write its files
rule-core-arg-004-why = A policy made of guesses would judge the wrong thing and look right.
rule-core-arg-004-fix = Give the answer that the message asks for, or make room for the file that it names.

rule-core-arg-005-title = `--all` judges only what is merged
rule-core-arg-005-why = Such a verdict asks for no contract, so a change could pass that nobody agreed to.
rule-core-arg-005-fix = Judge the change without `--all`. Use `--all` on the base branch or on a tag, with a clean working tree.

rule-core-note-001-title = rein.toml allows more than one version of rein
rule-core-note-001-why = Other machines may judge with another version, and CI refuses a range.
rule-core-note-001-fix = Pin one exact version, such as "=0.1.0".

rule-core-note-002-title = The change is linked as a chore
rule-core-note-002-why = A chore has no acceptance criteria, so no test has to show what it does.
rule-core-note-002-fix = See whether it really changes no behavior.

rule-core-note-003-title = A contract covers a whole top-level folder or more
rule-core-note-003-why = The wider a contract, the less it says about what may change.
rule-core-note-003-fix = See whether the contract could name fewer paths.

rule-core-note-004-title = A person has to confirm this criterion
rule-core-note-004-why = Its contract says that no test can show it.
rule-core-note-004-fix = Try what the criterion says, and say in the review that you did.

rule-core-note-005-title = Tests for a criterion may assert nothing
rule-core-note-005-why = rein only looks for assertions that rein.toml describes, in files that it lists.
rule-core-note-005-fix = Read the tests; declaring `assertion` and `test_files` under `[markers]` lets rein look.

rule-core-note-006-title = This change introduces rein
rule-core-note-006-why = The base has no rein.toml yet, so the change was judged by the one it brings.
rule-core-note-006-fix = Read rein.toml closely: every later change is judged by it.

rule-core-note-007-title = This change only edits the policy
rule-core-note-007-why = It was judged by the policy it brings, and the declared checks did not run.
rule-core-note-007-fix = See whether the new policy is weaker than the old one, and why.

rule-core-note-008-title = The change touches files that people must review
rule-core-note-008-why = The repository wants a person to look at these files whatever the checks say.
rule-core-note-008-fix = Read the listed files yourself.

rule-core-note-009-title = No server enforces this verdict
rule-core-note-009-why = rein.toml says `server = false`, so a change can be merged without passing.
rule-core-note-009-fix = Look at the verdict yourself before you merge.

rule-core-note-010-title = Something in a baseline is no longer there
rule-core-note-010-why = A test was renamed or deleted, came to the base later, or whatever measured it is gone.
rule-core-note-010-fix = Merge the base if this branch is behind, and restore a check that should not be gone; update the baseline on the base branch only for what is meant to be gone.

rule-core-note-011-title = There is no baseline to compare with
rule-core-note-011-why = Lost tests and new escapes go unseen until there is one.
rule-core-note-011-fix = Run `rein escapes --update-baseline` on the base branch and merge the file on its own. In the change that brings the first rein.toml, run it on that branch.

rule-core-note-012-title = The baseline does not know some of the tests
rule-core-note-012-why = If they disappear later, nothing will notice.
rule-core-note-012-fix = Once this is merged, run `rein escapes --update-baseline` on the base branch. In the change that brings the first rein.toml, run it on that branch.

rule-core-note-013-title = The change edits what a baseline accepts
rule-core-note-013-why = Later changes are compared with it, so what is dropped here is not missed any more.
rule-core-note-013-fix = Compare the listed entries with the code: each should be gone or accepted for a reason. If a baseline was removed or renamed, compare it with the old one.

rule-core-note-014-title = Debt and waivers that let something pass
rule-core-note-014-why = These tests or results are not checked, by a decision that somebody made earlier.
rule-core-note-014-fix = See whether each is still needed; `rein escapes` shows them all.

rule-core-note-015-title = A linter found something below `fail_on`
rule-core-note-015-why = The repository declared that these levels do not block.
rule-core-note-015-fix = Look at them in the result file of the check when you have the time.

rule-core-note-016-title = rein cannot see one kind of escape here
rule-core-note-016-why = The tool does not report it, or rein.toml does not describe it, so new ones go unseen.
rule-core-note-016-fix = Watch for it in review, or declare `skip` under `[markers]` for tests that are switched off.

rule-core-note-017-title = An accepted escape was edited or moved
rule-core-note-017-why = rein pairs it with an old one, but it could be a new one in its place.
rule-core-note-017-fix = See whether each listed line is still the escape that was accepted.

rule-core-note-018-title = There was no change to judge
rule-core-note-018-why = The commit is the base itself, or changes nothing. The checks may have run, but nobody asked for a contract.
rule-core-note-018-fix = Work on a branch, or name the commit before the change with `--base`.

rule-core-note-019-title = A merged commit was judged as a whole
rule-core-note-019-why = `--all` runs every check of the profile, whatever `when_changed` says. Contracts belong to changes, so none was asked for.
rule-core-note-019-fix = Nothing to do. To judge a change, leave out `--all`.
