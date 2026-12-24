#!/usr/bin/env bash
# Builds the rein that judges a change of rein itself: build-judge.sh <folder> <base>
#
# That is the rein of the change. Only while the change raises the version, the
# policy still asks for the one before, and then the base is built instead.
# First a pull request raises the version of the program, then another one the
# version in rein.toml.

set -euo pipefail

folder=$1
base=$2

asked_in() { git show "$1:rein.toml" | tr -d '\r' | sed -n 's/^rein = "=\([^"]*\)".*/\1/p'; }

# Like rein: a change of the policy is judged by its own.
if git diff --quiet "$(git merge-base "$base" HEAD)" HEAD -- rein.toml; then
    asked=$(asked_in "$base")
else
    asked=$(asked_in HEAD)
fi

cargo build --locked --bin rein
built=target/debug
# Such as `rein 0.1.0 (adb65f0)`.
if [ "$("$built/rein" --version | cut -d " " -f 2)" != "$asked" ]; then
    echo "This change has another version than $asked, so the base judges it"
    git worktree add --detach "$folder-source" "$base"
    built=$folder-source/target/debug
    (cd "$folder-source" && cargo build --locked --bin rein)
fi
mkdir -p "$folder"
for name in rein rein.exe; do
    if [ -f "$built/$name" ]; then cp "$built/$name" "$folder/"; fi
done
