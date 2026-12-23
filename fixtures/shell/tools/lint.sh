# Reports every TODO as SARIF. `lint:allow` in the same line suppresses it.
files=$(sh tools/scripts.sh src tests) || exit 2
mkdir -p out
IFS='
'
awk '
  BEGIN {
    printf "{\"version\": \"2.1.0\", \"runs\": [{"
    printf "\"tool\": {\"driver\": {\"name\": \"lint.sh\"}}, \"results\": ["
  }
  /TODO/ {
    printf "%s\n{\"ruleId\": \"TODO\", \"level\": \"warning\", ", separator
    printf "\"message\": {\"text\": \"finish this or open an issue\"}, "
    if (/lint:allow/) printf "\"suppressions\": [{\"kind\": \"inSource\"}], "
    printf "\"locations\": [{\"physicalLocation\": {"
    printf "\"artifactLocation\": {\"uri\": \"%s\"}, ", FILENAME
    printf "\"region\": {\"startLine\": %d}}}]}", FNR
    separator = ","
  }
  END { print "]}]}" }
' /dev/null $files > out/lint.sarif
