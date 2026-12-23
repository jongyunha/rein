# Prints the scripts below the given folders, one in each line: those that git
# knows, and new ones that are not ignored. Fails if git does.
for folder in "$@"; do
  files=$(git -c core.quotePath=false ls-files --cached --others \
    --exclude-standard -- "$folder/*.sh") || exit 2
  printf '%s\n' "$files" | while IFS= read -r file; do
    # A deleted file is still known to git until that is committed.
    if [ -f "$file" ]; then printf '%s\n' "$file"; fi
  done
done
