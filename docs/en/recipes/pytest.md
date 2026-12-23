# Python with pytest

An example to copy, not a promise: rein knows nothing about pytest. CI judges a
small project with exactly this `rein.toml` on Linux, macOS and Windows.

## What you need

- `rein` ([Install](../../../README.md#install)) and `pytest` on PATH. In a virtual
  environment, activate it first.
- At least one commit on `main`, and tests that pass.
- `__pycache__/` and `/.pytest_cache/` in `.gitignore`. Otherwise each run looks
  like a change.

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
and skip markers of pytest then:

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human "pyproject.toml,pytest.toml,.pytest.toml,pytest.ini,.pytest.ini,tox.ini,setup.cfg,**/conftest.py" --owner @you
```

## The complete rein.toml

```toml
rein = "=0.1.0"
lang = "en"

[ownership]
# All of them can change what pytest runs and reports.
human = [
  "pyproject.toml",
  "pytest.toml",
  ".pytest.toml",
  "pytest.ini",
  ".pytest.ini",
  "tox.ini",
  "setup.cfg",
  "**/conftest.py",
]

[[check]]
id = "python:test"
program = "pytest"
args = ["--junitxml=out/junit.xml"]
kind = "test"
results = { junit = "out/junit.xml" }
# 1: a test failed. 5: no test was found. Anything else judges nothing.
exit = { pass = [0, 5], fail = [1], error = [] }
timeout = "5m"

[markers]
test_files = ["tests/**/*.py"]
skip = ['\bpytest\.mark\.(skip|skipif|xfail)\b', '\bpytest\.skip\(']
assertion = ['^\s*assert\b', '\bpytest\.raises\(']
comment = ["#"]
```

## What to watch out for

- pytest ends in 5 if it finds no test. The `rein.toml` above calls that a pass
  of the tool, and rein itself answers with 3: without a test nothing can be
  decided.
- A test file that cannot be imported makes pytest end in 2, and rein as well:
  nothing was judged. Look at your change first.
- `conftest.py` can change what every test does. That is why people own it, also
  in subfolders.
- `test_files` names the folder `tests`. If your tests are elsewhere, change it:
  rein ends in 3 if the pattern finds no file.
- With `uv` or `poetry` name the tool that starts pytest: `program = "uv"` and
  `args = ["run", "pytest", "--junitxml=out/junit.xml"]`. Commit its lock file
  first, or the first run looks like a change.
