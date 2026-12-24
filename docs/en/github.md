# GitHub

A verdict on your own computer is advice. This page makes it a condition: nothing
gets into the main branch without a `0`.

## What you need

- `rein.toml` on the main branch, or in the same pull request: see
  [Getting started](getting-started.md).
- An exact version in it, such as `rein = "=0.1.1"`.
- A public repository, or a paid plan. On the free plan GitHub has no rulesets and
  no required reviews from code owners for private repositories.
- An account of its own for the agent, if a person shall review its work. GitHub
  lets nobody approve their own pull request.

## Set it up

```sh
rein init --enforce github --owner @you
```

rein writes three files, if they are not there, and changes nothing on GitHub:

| File | What it does |
|---|---|
| `.github/workflows/rein.yml` | Judges every pull request |
| `.github/rein-ruleset.json` | The rules for the main branch, for you to import |
| `CODEOWNERS` | Says who reviews |

1. In the workflow, install what your checks need, at the line that says so. For
   pytest that is `- run: pipx install pytest`. Run nothing there that a pull
   request can change.
2. Merge the files. The workflow has to be there before it can be required. If
   `rein.toml` is new as well, all go into one pull request. If it is on the main
   branch already, make two: first `CODEOWNERS` alone, because it belongs to the
   policy, then the files in `.github/` with a contract. `rein contract new server
   --chore` with `covers = [".github/**"]` is enough.
3. On GitHub open Settings → Rules → Rulesets → New ruleset → Import a ruleset, and
   choose `.github/rein-ruleset.json`.
4. If `rein.toml` says `server = false`, change it to `true` in a pull request of
   its own. From now on that is true.

Try it: open a pull request that changes code without a contract. The check
`verdict` has to fail, and the button to merge has to stay locked.

## If you are alone

If only one account works in the repository, nobody can approve anything. Then
leave the review out:

```sh
rein init --enforce github --no-owner-review
```

The verdict is still required. But a change to the policy itself, such as a check
that was removed, can now be merged without anybody having looked at it.

Leave out step 4: keep `server = false`. `true` says that the server requires a
review as well, and rein would ask for a CODEOWNERS that names the reviewers.

## What the ruleset says

- Changes reach the main branch only through a pull request. Nobody can push to
  it, delete it or rewrite it, and nobody is excepted, also no administrator.
- The job `verdict` has to pass, on top of the newest main branch.
- An owner has to approve, and again after each new commit.

`verdict` always runs and looks at what `judge` said. If you require `judge`
itself, a job that was skipped counts as passed for GitHub.

The job has that name only in pull requests to the default branch. GitHub keeps a
result with the commit, and the same commit could have passed in a pull request to
another branch, with another policy.

If you add jobs of your own that have to pass, name them in `needs` of `verdict`,
and look at their results there too.

## The action

The workflow calls the action of this repository. In a workflow of your own it
needs these steps:

```yaml
- uses: actions/checkout@v7
  with:
    ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}
    fetch-depth: 0
    persist-credentials: false
- uses: jongyunha/rein@v0.1.1
```

`ref` and `fetch-depth` are needed: GitHub checks out a merge that nobody wrote,
and only its last commit. Without them the action ends in `2` and says so.
`persist-credentials: false` keeps the token of GitHub out of reach of the checks.

| Input | Meaning | Default |
|---|---|---|
| `profile` | `full` or `fast` | `full` |
| `lang` | `en` or `ko` | the one of `rein.toml` |
| `base-url` | A mirror to get rein from. Its files are compared with the checksums there, but nobody has signed them | the releases on GitHub |

| Output | Meaning |
|---|---|
| `exit-code` | `0`, `1`, `2` or `3`, as everywhere |
| `base` | The commit that the change was compared with |
| `head` | The commit that was judged |

It works with the events `pull_request` and `merge_group`, also for pull requests
from forks. Which version of rein judges is up to `rein.toml`. The action
downloads it and runs it only if this repository has signed it for that version.
The tag behind `@` only chooses the action.

## What is left

- A pull request can change the workflow that judges it. The review of
  `.github/` prevents that. An organization can also require a workflow that the
  pull request cannot change, in its own rulesets; a single repository cannot.
- The ruleset accepts a `verdict` from GitHub Actions, and not only from this
  workflow. Whoever may push a branch can bring a workflow that sets it on the
  commit of another pull request. Give an agent a token that cannot write
  workflows, or let it work from a fork.
- Whoever may change the settings of the repository can switch the ruleset off.
  Give an agent no such account or token.
- If an agent uses the account of a person, it can approve in the name of that
  person.
- There is no way around the rules for emergencies. If the policy is broken and
  blocks everybody, a pull request that changes only the policy is judged by the
  new one.

[What a verdict is worth](../../TRUST.md) has the full list.
