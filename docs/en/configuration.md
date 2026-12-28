# Configuration

`rein.toml` at the top of the repository says what is checked and who decides.
There is no other configuration. A key that rein does not know is an error, so
that a typing mistake never switches something off.

`rein init` writes a first one. `rein check self` says whether it fits together,
without running a check. `rein schema config` prints a JSON Schema for editors.
The examples on this page are the parts of one file.

## The file itself

```toml
rein = "=0.1.2"
lang = "en"
```

| Key | Meaning | Default |
|---|---|---|
| `rein` | The version that judges. CI accepts only an exact one such as `=0.1.2`; on your own computer a range such as `0.1` works too | has to be there |
| `lang` | The language of what rein says: `en` or `ko`. `--lang` and `REIN_LANG` come first | that of the system, else `en` |

## `[[check]]`

A command that rein runs. `fast` and `full` each need at least one check without
`when_changed`, if you use them.

```toml
[[check]]
id = "api:test"
program = "pytest"
args = ["--junitxml={junit_dir}/api.xml"]
cwd = "services/api"
when_changed = ["services/api/**"]
kind = "test"
results = { junit = "{junit_dir}/api.xml" }
exit = { pass = [0, 5], fail = [1], error = [] }
timeout = "5m"

[[check]]
id = "repo:lint"
program = "ruff"
args = ["check", "--output-format=sarif", "--output-file={out_dir}/ruff.sarif"]
profile = ["fast", "full"]
kind = "lint"
results = { sarif = "{out_dir}/ruff.sarif" }
sarif = { rule_prefix = "RUFF", fail_on = ["warning", "error"] }

[[check]]
id = "repo:migrations"
program = "./tools/check-migrations.sh"
profile = ["full"]
rule = "APP-DB-001"
```

| Key | Meaning | Default |
|---|---|---|
| `id` | `<name>` or `<scope>:<name>`, in lower case | has to be there |
| `program` | What is started: a name on PATH, or a path from `cwd`. There is no shell, so `&&`, `*` and `$X` mean nothing | has to be there |
| `args` | Its arguments, one string each. See [placeholders](#placeholders) | none |
| `cwd` | The folder it runs in, from the top of the repository | the top |
| `when_changed` | [Patterns](#patterns). If no changed file matches, the check is left out, and rein says so | it always runs |
| `profile` | Whether it runs in `rein verify fast`, `rein verify full` or both | both |
| `kind` | `test`, `lint`, `build` or `other`. A `test` has to declare its test results | `other` |
| `results.junit` | The JUnit XML file that it writes | none |
| `results.test_results` | Instead of `results.junit`: a file as `rein schema test-results` describes it | none |
| `results.sarif` | The SARIF 2.1.0 file that it writes. Needs `sarif` | none |
| `sarif.rule_prefix` | Goes before the rules of the linter: `F401` becomes `RUFF-F401` | has to be there with `results.sarif` |
| `sarif.fail_on` | The levels that block: `note`, `warning`, `error`. The lowest one counts, with all above it | has to be there with `results.sarif` |
| `exit.pass` | Exit codes that mean: nothing found | `0`; has to be there if you write `exit` |
| `exit.fail` | Exit codes that mean: something is wrong with the code. rein ends in `1` | every other code |
| `exit.error` | Exit codes that mean: the tool itself did not work. rein ends in `2`. If `fail` is declared, all codes that stand nowhere belong here | none |
| `exit.undecided` | Exit codes that mean: the check could not tell, for example because a server that it needs did not answer. rein ends in `3`, also if another check found something | none |
| `rule` | A rule of your own that a failure is reported under, see [`[rules]`](#rules) | the rule of rein |
| `timeout` | Such as `90s`, `10m` or `1h`, at most `24h`. After that rein ends in `3` | `10m` |

Paths in `results` start at the top of the repository, also with `cwd`. The name
of the file may contain `*`, for tools that write many. rein deletes these files
before the check runs, so that it never reads an old result. Let git ignore them.

If each module has a folder of its own for results, write the folders as a
[pattern](#patterns). rein reads the results of all of them:

```toml
results = { junit = "**/build/test-results/test/*.xml" }
```

With such a pattern rein deletes nothing and ends in `2` if git tracks one of the
files, or if one of them holds no results. It does not look into links, `.git`,
`.rein` and other git repositories. If a single module writes no results, the
others still count; compared with the baseline its tests are then missing.

### Before a release

On the base branch nothing differs from the base, so every check with
`when_changed` is left out there. This runs all of them:

```sh
rein verify full --all
```

It judges the commit that you are on as a whole, by the policy and the baselines
in it. It asks for no contract, so rein refuses it with `2` if that commit is not
merged or if files were changed. For a branch other than the default one, name it
with `--base`.

### Placeholders

| In `args` and `results` | Stands for |
|---|---|
| `{out_dir}` | A new folder for this check in this run |
| `{junit_dir}` | A folder in it, for JUnit files |
| `{changed_files_manifest}` | A file that lists the changed files, one path in each line; only in `args` |
| `{merge_base}` | The full ID of the commit that the change is compared with; only in `args` |

A check that compares the change with the base itself should take `{merge_base}`
and not look for the commit on its own. Then it cannot differ from the one of rein. For example, these show what was added,
modified or deleted, and what a file said before:

```sh
git diff --name-status "$1"
git show "$1:db/schema.sql"
```

A test check that only runs the tests of changed files has to use
`{changed_files_manifest}`. With `{merge_base}` alone rein expects all tests, and
reports the others as gone.

Write `{{` and `}}` for braces that are meant as such.

### Patterns

Paths from the top of the repository. `*` and `?` stay within one folder, `**` is
any number of folders and stands alone between slashes: `src/**/*.py`. Without
`**` or `*` a pattern names one file. `!`, `{a,b}` and `[ab]` are not supported,
because CODEOWNERS cannot say them.

## `[ownership]`

```toml
[ownership]
human = ["pyproject.toml", "tools/**"]
```

| Key | Meaning | Default |
|---|---|---|
| `human` | [Patterns](#patterns) of files that people have to review, on top of those below | none |

These always belong to people: `rein.toml`, `rules.md`, `CODEOWNERS`,
`.rein/baseline/`, `contracts/`, `TRUST.md`, `.github/`, `.claude/`, `.codex/`,
`.cursor/`, and a `program` that is a file of the repository. rein cannot know
who changed a file. It checks that CODEOWNERS names an owner for each of them, and
lists the changed ones for the reviewer. Requiring the review is up to
[the server](github.md).

Add the settings of your test tool and linter, and scripts that a check only
names in `args`.

## `[enforce]`

```toml
[enforce]
server = true
```

| Key | Meaning | Default |
|---|---|---|
| `server` | Whether the server refuses to merge without a verdict and a review of an owner. You state this, and rein believes you | `true` |

Write `false` until both are true. Then every verdict says so, and CODEOWNERS is
not checked.

## `[markers]`

What no result file says: whether a test asserts anything, and which tests are
switched off in the source. Without this section rein does not look, and says so.

```toml
[[markers]]
test_files = ["services/api/tests/**/*.py"]
assertion = ['^\s*assert\b', '\bpytest\.raises\(']
skip = ['\bpytest\.mark\.(skip|skipif|xfail)\b', '\bpytest\.skip\(']
comment = ["#"]
```

| Key | Meaning | Default |
|---|---|---|
| `test_files` | [Patterns](#patterns) of the files with tests. If nothing matches, rein ends in `3` | has to be there |
| `assertion` | Regular expressions for a line that asserts something. A test for a criterion needs one | none |
| `skip` | Regular expressions for a line that switches a test off. A new one blocks | none |
| `comment` | What starts a comment, such as `//`, or both ends with `…` between them, such as `/*…*/`. Comments are not searched | none |

At least one of `assertion` and `skip` has to be there. Single quotes keep the
backslashes as they are.

To see what your patterns find, run this. It shows the lines of each pattern, also
of those that find nothing, and takes `rein.toml` as it is in your folder:

```sh
rein escapes --markers
```

Use `[markers]` for one set of patterns. For multiple suites, use `[[markers]]`
for each, as in the Python example above and the Kotlin and TypeScript examples
below. Only the web tests count `expect(...)` as an assertion.

```toml
[[markers]]
test_files = ["api/src/test/**/*.kt"]
assertion = ['\bshouldBe\b', '\bassertEquals\(']
skip = ['@Disabled\b']
comment = ["//", "/*…*/"]

[[markers]]
test_files = ["web/src/**/*.test.ts", "web/src/**/*.test.tsx"]
assertion = ['\bexpect\s*\(']
skip = ['\b(it|test|describe)\.skip\b']
comment = ["//", "/*…*/"]
```

Each group needs at least one matching file or `rein verify` exits with `3`.
If a file matches several groups, each applies its own comment and marker
patterns. A group without `assertion` does not check for empty tests. A skip
on the same line counts once, even when several groups find it.

With multiple groups, `rein escapes --markers` numbers them from 1 in declaration
order. In JSON each pattern carries that number in `group`.

## `[rules]`

```toml
[rules]
prefix = "APP"
```

| Key | Meaning | Default |
|---|---|---|
| `prefix` | What the IDs of your own rules start with: 2 to 10 capital letters and digits, and not `CORE` | has to be there with `[rules]` |

With this section rein reads `rules.md` at the top of the repository. Each rule
there says why it exists, how to fix a violation, and which check finds it:

```markdown
## APP-DB-001 Every migration can be undone

- check: repo:migrations
- why: a failed release has to be rolled back
- fix: add a down script
```

Write `check: review-only` for a rule that people look after. `rein rules` lists
all rules, and `rein rules APP-DB-001` explains one.

## `[redact]`

```toml
[redact]
env = ["DATABASE_URL"]
```

| Key | Meaning | Default |
|---|---|---|
| `env` | Environment variables whose values never appear in what rein shows and records. A value of fewer than 4 characters is not hidden | none |

Common tokens, such as those of GitHub, and private keys are always left out.

If a check fails and its result files do not say why, the verdict shows the last
20 lines of its `stderr.log` and `stdout.log`, and so does `summary.json`. Name the
secrets here that a check could print.

This is a safety net. To look for secrets in your code, declare a check with a tool
for that.

## `[[waiver]]`

Allows one exception until a certain day.

```toml
[[waiver]]
rule = "CORE-TEST-003"
check = "api:test"
tests = ['tests.test_mail :: test_sends_a_mail']
reason = "The mail server for tests is being replaced"
expires = "2027-01-31"
approved_by = "@you"
```

| Key | Meaning | Default |
|---|---|---|
| `rule` | `CORE-TEST-002` (tests are gone), `CORE-TEST-003` (skipped), `CORE-ESC-001` (a lint result is suppressed) or `CORE-ESC-002` (switched off in the source) | has to be there |
| `check` | The check that it is about | has to be there, except with `CORE-ESC-002`, where it may not |
| `tests` | The tests, exactly as rein prints them. For the two rules that begin with `CORE-TEST` | has to be there with those |
| `escapes` | The same for the two rules that begin with `CORE-ESC` | has to be there with those |
| `reason` | Why | has to be there |
| `expires` | The last day, in UTC | has to be there |
| `approved_by` | Who decided | has to be there |

A waiver only counts once it is merged, so nobody can excuse the change they are
working on. After the last day it blocks every change until somebody removes it.
Each verdict lists all waivers with that day.

## Who may change it

`rein.toml`, `rules.md`, CODEOWNERS and the baselines in `.rein/baseline/` are the
policy. A change is judged by the policy of the branch that it goes into and not by
its own. A pull request that changes both the policy and something else is
blocked.

There are two exceptions, and a person has to look at both:

- A pull request that changes only the policy needs no contract. rein checks
  whether the new policy fits together and runs none of the checks. Its `0` says
  nothing about the code.
- The change that brings the first `rein.toml` is judged by that one, without
  contracts.

After merging new tests, bring the baseline up to date in such a pull request, or
nobody will notice when they get lost:

```sh
rein escapes --update-baseline
```

The change that brings the first `rein.toml` needs no second pull request: run the
command on its branch, and commit `.rein/baseline/` together with `rein.toml`.
