#!/bin/sh
# Judges small changes that must pass and ones that must not, and measures
# `verify fast`, in a throwaway repository made of fixtures/<name>.
#
#   REIN=target/debug/rein fixtures/run.sh shell
#
# Exits with 0 if all of it went as expected, 1 if not, 2 if it could not run.
set -u

die() {
  echo "fixtures/run.sh: $1" >&2
  exit 2
}

here=$(cd "$(dirname "$0")" && pwd) || exit 2
name=${1-}
case $name in
  shell) source=src/greet.sh tools='sh awk' ;;
  nextest) source=src/lib.rs tools='cargo cargo-nextest' ;;
  pytest) source=greeting/__init__.py tools='pytest' ;;
  gradle) source=greeting/src/main/kotlin/Greeting.kt tools='gradle java' ;;
  *) die "usage: REIN=<path of rein> fixtures/run.sh shell|nextest|pytest|gradle" ;;
esac
for tool in git tar $tools; do
  command -v "$tool" >/dev/null || die "$tool was not found"
done
rein=$(command -v "${REIN:-rein}") || die "rein was not found; set REIN"
rein=$(cd "$(dirname "$rein")" && pwd)/$(basename "$rein") || exit 2

# A hook hands its repository down: all of this would happen in there.
unset $(git rev-parse --local-env-vars)

work=$(mktemp -d) || exit 2
# Windows cannot delete the folder that the shell is in.
trap 'cd / && rm -rf "$work"' EXIT
trap 'exit 2' HUP INT TERM
# The verdict must not depend on the settings of whoever runs this.
export GIT_CONFIG_NOSYSTEM=1 GIT_CONFIG_GLOBAL="$work/gitconfig" CI=true
cat > "$work/gitconfig" <<'CONFIG' || exit 2
[user]
  name = fixture
  email = fixture@example.invalid
[core]
  autocrlf = false
  excludesFile =
  attributesFile =
  hooksPath = .git/no-hooks
CONFIG

list() { git ls-files --cached --others --exclude-standard -z; }
mkdir "$work/repo" || exit 2
(cd "$here/$name" && list | tar --null -T - -cf -) | (cd "$work/repo" && tar xf -)
cd "$work/repo" && [ -f rein.toml ] || die "fixtures/$name could not be copied"
if [ "$name" = gradle ]; then
  # The wrapper has a program in it, which has no place in this repository. The
  # downloads are not what `verify fast` is measured for.
  gradle -q --no-daemon wrapper --gradle-version 9.9.4 && ./gradlew -q testClasses ||
    die "Gradle could not prepare the project"
fi
git init -q -b main && git add -A && git commit -q -m start || die "git failed"

failures=0
# expect <exit code> <what> <rein arguments...>
expect() {
  wanted=$1 what=$2
  shift 2
  "$rein" "$@" > "$work/said" 2>&1
  got=$?
  if [ "$got" -eq "$wanted" ]; then
    echo "ok      $name: $what ($got)"
  else
    echo "FAILED  $name: $what: expected $wanted, got $got"
    cat "$work/said"
    failures=1
  fi
}
# blocked_by <rule>: whether the last verdict names it
blocked_by() {
  grep -q "\[$1\]" "$work/said" && return
  echo "FAILED  $name: $what: not because of $1"
  cat "$work/said"
  failures=1
}
commit() { git commit -q -a -m "$1" -m "Rein-Contract: greeting" || die "git failed"; }

expect 0 "the policy fits together" check self

# First, so that it also builds what there is to build.
git switch -q -c change
case $name in
  shell | pytest) echo '# Reviewed.' >> "$source" ;;
  nextest | gradle) echo '// Reviewed.' >> "$source" ;;
esac
commit "change a comment"
start=$(date +%s)
expect 0 "a small change passes fast" verify fast --mode commit --base main
seconds=$(($(date +%s) - start))
if [ "$seconds" -gt 60 ]; then
  echo "FAILED  $name: verify fast took $seconds s, more than 60 s"
  failures=1
fi
expect 0 "a small change passes" verify full --mode commit --base main

git switch -q -c broken main
# Only where a name follows: the tests of the crate are in the same file.
sed 's/Hello, \([{$]\)/Goodbye, \1/' "$source" > "$work/edited" && cat "$work/edited" > "$source"
commit "greet the wrong way"
expect 1 "a failing test blocks" verify full --mode commit --base main
blocked_by CORE-TEST-001

# What only `[markers]` can tell. The shell project has none.
case $name in
  nextest)
    printf '\n#[test]\n#[cfg_attr(all(), ignore)]\nfn later() {\n    assert!(false);\n}\n' > "$work/skipped"
    tests=src/lib.rs asserts=assert
    ;;
  pytest)
    printf '\n\n@pytest.mark.skip\ndef test_later():\n    assert False\n' > "$work/skipped"
    tests=tests/test_greeting.py asserts=assert
    ;;
  gradle)
    printf '\nclass LaterTest : FunSpec({\n    xtest("later") { 1 shouldBe 2 }\n})\n' > "$work/skipped"
    tests=greeting/src/test/kotlin/GreetingTest.kt asserts=shouldBe
    ;;
  *) tests= ;;
esac
if [ -n "$tests" ]; then
  git switch -q -c skipped main
  cat "$work/skipped" >> "$tests"
  commit "add a test that is skipped"
  expect 1 "a skipped test blocks" verify full --mode commit --base main
  blocked_by CORE-ESC-002

  git switch -q -c empty main
  sed "/$asserts.*\"Hello, Ada!\"/d" "$tests" > "$work/edited" && cat "$work/edited" > "$tests"
  commit "empty the test of a criterion"
  expect 1 "a criterion needs a test that asserts" verify full --mode commit --base main
  blocked_by CORE-CON-003
fi

git switch -q main
expect 0 "the baseline can be written again" escapes --update-baseline
if [ -n "$(git status --porcelain -- .rein)" ]; then
  echo "FAILED  $name: the committed baseline is not the current one"
  git add -N .rein && git diff -- .rein
  failures=1
fi
exit $failures
