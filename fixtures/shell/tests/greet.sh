# Every function that starts with `test_` is a test. One that returns 77 is
# skipped, and the first command that fails ends a test and fails it. `# criterion:` names what it shows.

. ./src/greet.sh

# criterion: greeting::AC-001
test_greets_by_name() {
  [ "$(greet Ada)" = "Hello, Ada!" ]
}

# criterion: greeting::AC-002
test_needs_a_name() {
  status=0
  greet 2>/dev/null || status=$?
  [ $status -eq 2 ]
}

test_keeps_spaces_in_a_name() {
  [ "$(greet "Ada  Lovelace")" = "Hello, Ada  Lovelace!" ]
}
