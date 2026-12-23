# Fails if a script cannot be parsed.
files=$(sh tools/scripts.sh src tests) || exit 2
status=0
IFS='
'
for file in $files; do
  sh -n "$file" || status=1
done
exit $status
