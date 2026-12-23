# Runs the tests below tests/, each in a shell of its own, and writes the
# results as `rein schema test-results` describes. Exits with 1 if one failed,
# with 2 if a test cannot be read. A test ends at the first command that fails.
files=$(sh tools/scripts.sh tests) || exit 2
mkdir -p out
IFS='
'
failed=0
separator=
{
  printf '{"format": "rein-test-results", "version": 1, "tests": ['
  for file in $files; do
    tests=$(awk '
      /^# criterion: / { criterion = $3; next }
      /^test_[A-Za-z0-9_]*\(\)/ { sub(/\(.*/, ""); print $0 "=" criterion }
      /^[ \t]*(function[ \t]+test_|test_[A-Za-z0-9_]*[ \t]*\()/ {
        print FILENAME ":" FNR ": write a test as `test_name() {`" > "/dev/stderr"
        exit 2
      }
      { criterion = "" }
    ' "$file") || exit 2
    for entry in $tests; do
      name=${entry%%=*}
      criterion=${entry#*=}
      sh -c 'set -e; . "./$1"; "$2"' sh "$file" "$name" >&2
      case $? in
        0) status=passed ;;
        77) status=skipped ;;
        *) status=failed failed=1 ;;
      esac
      printf '%s\n{"suite": "%s", "name": "%s", "status": "%s"' \
        "$separator" "$file" "$name" "$status"
      printf ', "file": "%s", "criteria": [%s]}' \
        "$file" "${criterion:+\"$criterion\"}"
      separator=,
    done
  done
  printf ']}\n'
} > out/tests.json
exit $failed
