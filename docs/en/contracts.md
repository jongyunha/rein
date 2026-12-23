# Contracts

A contract says what has to be true after a change. It is written before the
code, or together with it, and it stays in the repository. rein lets no change
pass that belongs to none.

## Write one

```sh
rein contract new login-lockout
```

This makes the folder `contracts/login-lockout/` with two files. `spec.md` says in
your own words what changes, for whom and why. `acceptance.toml` is what rein
reads:

```toml
kind = "feature"
status = "active"
covers = ["src/auth/**", "tests/auth/**"]

[[criterion]]
id = "AC-001"
kind = "ensures"
text = "After 5 wrong passwords the account is locked for 15 minutes"
verify = "test"

[[criterion]]
id = "AC-002"
kind = "invariant"
text = "The page never says whether the account exists"
verify = "test"
```

| Key | Meaning | Default |
|---|---|---|
| `kind` | `feature`, or `chore` for work that changes no behavior | has to be there |
| `status` | `active` or `closed`. No later change can link a closed one | `active` |
| `covers` | The files that a change under this contract may touch, as [patterns](configuration.md#patterns) | has to be there |
| `criterion` | What has to be true. A `feature` needs at least one | none |

A criterion has an `id`, such as `AC-001`, and a `text`. Its `kind` is for people:
`requires` for what has to hold before, `ensures` for what holds after,
`invariant` for what always holds. `verify` is `test`, or `manual` if only a
person can tell. rein lists the manual ones for the reviewer and does not wait
for them.

Look at a contract the way a lazy program would: what is the least it could do
and still satisfy every criterion? If that is not good enough, a criterion is
missing.

## Link the tests

Each criterion with `verify = "test"` needs a test that ran and passed in this
run. The test names it as `<contract>::<criterion>`, here
`login-lockout::AC-001`:

- In its name. Case does not matter, and `_` is the same as `-`, so that a
  function `ac_001_locks_after_five` in a module `login_lockout` counts, if your
  tool writes the module into the name.
- Or, if a name cannot hold that, in the property `rein-criterion` of the test in
  the JUnit file. In pytest that is
  `record_property("rein-criterion", "login-lockout::AC-001")`.
- A tool that writes `rein schema test-results` has the field `criteria` for it.

`AC-001` alone does not count: it could be left over from another contract.

`rein contract status` shows the linked contracts and which criteria are open.

## What counts as the change

rein compares your work with the commit where your branch left the main branch. It
takes the main branch of `origin`, and without one the local `main` or `master`.
`--base <ref>` names another one.

So work on a branch of your own. After a commit made on `main` itself nothing
differs from it, as long as there is no `origin`: rein had nothing to judge, says
so, and ends in `0`.

## Link a change

| Situation | What to do |
|---|---|
| The contract is new in this change | Nothing: it is linked |
| It was merged before | `Rein-Contract: login-lockout` in the last paragraph of a commit message |
| The same, but nothing is committed yet | `rein verify fast --contract login-lockout` |

Every changed file has to be covered by a linked contract. Contracts themselves
are not counted, and neither are the policy files such as `rein.toml`, which go
[into a pull request of their own](configuration.md#who-may-change-it).

A change by a bot, such as an update of a dependency, needs a contract as well. A
person adds an empty commit with the trailer:

```sh
git commit --allow-empty -m "Accept the update" -m "Rein-Contract: dependencies"
```

## When behavior does not change

Documents, dependencies and refactoring need no criteria:

```sh
rein contract new dependencies --chore
```

```toml
kind = "chore"
covers = ["Cargo.toml", "Cargo.lock"]
```

In return a `chore` may not end up with fewer tests than before or skip a single
one, and rein tells the reviewer that it was a `chore`.

## Change a contract

A merged contract is changed in a pull request that holds nothing but contracts.
Otherwise code could make the promise weaker that it does not keep. It is
accepted when somebody reviews and merges it.

If an agent finds a contract wrong, it should not change it to pass. It should say
which criterion stays open and why, and stop.

## Exceptions

Sometimes a skipped test or a suppressed lint result is right for a while. A
person allows it with a [waiver](configuration.md#waiver): it names
exactly one thing, a reason and a last day, and is merged on its own before the
change that needs it. There is no waiver for a missing contract or a failing test.
