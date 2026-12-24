# Getting started

You make a small project, let rein judge it, get blocked, and pass. It takes
about ten minutes. The example uses Python and pytest, because they need few
files. rein knows neither of them, and every step is the same with other tools.

## What you need

- `rein` on PATH: see [Install](../../README.md#install).
- git, Python and pytest. `pipx install pytest` puts pytest on PATH.
- A shell as on Linux or macOS. On Windows use Git Bash.

## A project with one test

```sh
mkdir shop
cd shop
git init -b main
mkdir tests
```

Save this as `pricing.py`:

```python
def total(prices):
    return sum(prices)
```

This as `tests/test_pricing.py`:

```python
from pricing import total


def test_total_adds_the_prices():
    assert total([1000, 2500]) == 3500
```

This as `pyproject.toml`, so that the test finds the code:

```toml
[tool.pytest.ini_options]
pythonpath = ["."]
```

And this as `.gitignore`. A file that a check leaves behind looks like a change
of the sources, unless git ignores it:

```gitignore
__pycache__/
/.pytest_cache/
```

```sh
git add -A
git commit -m "A shop"
```

## Let rein in

`rein init` asks for what it has to know. Here the answers are options, so that
you can copy them:

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human pyproject.toml
```

- `--test` and `--test-results`: the command, and the file it writes.
- `--human`: files that decide what the command checks. People review changes to
  them.

It still asks for a linter and for a reviewer: press Enter both times. Without a
reviewer rein writes down that no server enforces its verdict, and every verdict
will remind you of that. The page on [GitHub](github.md) shows how to change it.

These files are new:

| File | What it is for |
|---|---|
| `rein.toml` | The checks, and who owns what: the [configuration](configuration.md) |
| `AGENTS.md` | Tells an agent how to work with rein |
| `TRUST.md` | Tells people what a verdict is worth |
| `.rein/baseline/tests.json` | The tests that exist, so that a lost one is noticed |

rein also adds two lines to `.gitignore`: its own output, and the results of the
tests.

```sh
git add -A
git commit -m "Use rein"
```

Codex and Cursor read `AGENTS.md`. Claude Code reads `CLAUDE.md`: put the line
`@AGENTS.md` into it.

## Get blocked

Now you play the agent. Delivery shall be free from 30000 on:

```sh
git switch -c free-delivery
```

Save this as `pricing.py`:

```python
def total(prices):
    return sum(prices)


def delivery(prices):
    return 0 if total(prices) >= 30000 else 3000
```

```sh
rein verify full
```

The tests pass, and the exit code is `1` all the same. This and the outputs below
are shortened:

```text
  PASS  repo:test     0.1s  (1 test)
[CORE-CON-001] No contract covers this change (1 paths) → create one with `rein contract new <id>`, ...
    pricing.py
verdict: 1 violation
```

`rein rules CORE-CON-001` says why this rule exists.

## Say what has to be true

```sh
rein contract new delivery
```

This makes two files. Save this as `contracts/delivery/acceptance.toml`:

```toml
kind = "feature"
status = "active"
covers = ["pricing.py", "tests/test_pricing.py"]

[[criterion]]
id = "AC-001"
kind = "ensures"
text = "Delivery is free from 30000 on, and costs 3000 below that"
verify = "test"
```

And this as `contracts/delivery/spec.md`:

```markdown
# delivery

Customers who order for 30000 or more pay nothing for delivery, so that a large
order is worth it.
```

```sh
rein verify full
```

Now it is `3`. The change has a contract, but nothing shows that the contract
holds:

```text
[CORE-CON-006] No test that passed in this run is paired with delivery AC-001 → put this in the test name: `delivery::AC-001`
verdict: 3 undecidable
```

## Show that it is true

A Python name cannot hold `::`, so the test says it with a property. Save this as
`tests/test_pricing.py`:

```python
from pricing import delivery, total


def test_total_adds_the_prices():
    assert total([1000, 2500]) == 3500


def test_delivery_is_free_from_30000_on(record_property):
    record_property("rein-criterion", "delivery::AC-001")
    assert delivery([29999]) == 3000
    assert delivery([30000]) == 0
```

```sh
rein verify full
```

```text
  PASS  repo:test     0.1s  (2 tests)
verdict: 0 pass
```

Above the verdict stand a few notes. They block nothing. They say what a reviewer
should look at, such as a new contract.

A test that never failed proves nothing. Write `>` instead of `>=` in
`pricing.py` and run `rein verify full` again: it ends in `1` and names the test.
Then put the `>=` back.

```sh
git add -A
git commit -m "Free delivery from 30000 on"
rein verify full --mode commit
```

`--mode commit` judges what you have committed since the branch left `main`, and
wants a folder without other changes. CI does the same.

## What next

- Judge each push before it leaves your computer: `rein setup`, once per clone.
- Let the server refuse what does not pass: [GitHub](github.md).
- Write contracts for your own work: [Contracts](contracts.md).
- Use your own tools: the [configuration](configuration.md), and examples for
  [Gradle](recipes/gradle.md), [nextest](recipes/nextest.md) and
  [pytest](recipes/pytest.md).
- If rein does not work somewhere, `rein doctor` says what is missing.
