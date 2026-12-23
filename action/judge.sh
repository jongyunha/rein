#!/usr/bin/env bash
# Judges the head of a pull request with the version of rein that its policy
# asks for. action.yml calls this and says everything in the environment:
#
#   EVENT               pull_request or merge_group
#   BASE_SHA, HEAD_SHA  the commits that the event names
#   PROFILE             full or fast
#   REIN_LANG           en or ko; the language of rein.toml without it
#   REIN_BIN_DIR        where rein is installed to
#   GH_TOKEN            to look up the signature of rein
#   REIN_BASE_URL       a mirror of the releases, whose files nobody has signed
#
# Ends with the exit code of `rein verify`, and with 2 if there was no verdict.
# Bash 3.2 has to understand this.

set -uo pipefail

EVENT=${EVENT:-}
BASE_SHA=${BASE_SHA:-}
HEAD_SHA=${HEAD_SHA:-}
PROFILE=${PROFILE:-}
# For rein, an empty one is none.
if [ -z "${REIN_LANG:-}" ]; then unset REIN_LANG; fi
# The checks are the code of the pull request and have no use for it.
token=${GH_TOKEN:-}
unset GH_TOKEN

# Also with the backslashes of Windows.
here=${BASH_SOURCE[0]}
here=$(cd "${here%[/\\]*}/.." && pwd) || exit 2

# In English and in Korean.
say() {
    case ${REIN_LANG:-} in
        ko*) printf '%s\n' "$2" ;;
        *) printf '%s\n' "$1" ;;
    esac
}

summary() { cat >>"${GITHUB_STEP_SUMMARY:-/dev/null}"; }

finish() {
    printf '%s\n' "exit-code=$1" "base=$base" "head=$head" >>"${GITHUB_OUTPUT:-/dev/null}"
    exit "$1"
}

# Set once they are known to be commits.
base=
head=

# stop <English> <Korean> [<lines to copy>]
stop() {
    local text
    text=$(say "$1" "$2")
    printf '::error title=rein::%s\n' "$text"
    if [ $# -gt 2 ]; then printf '\n%s\n\n' "$3"; fi
    {
        printf '### rein: 2\n\n%s\n' "$text"
        if [ $# -gt 2 ]; then printf '\n```yaml\n%s\n```\n' "$3"; fi
    } | summary
    finish 2
}

# shellcheck disable=SC2016 # For the workflow, not for this shell.
checkout='- uses: actions/checkout@v7
  with:
    ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}
    fetch-depth: 0
    persist-credentials: false'

is_commit() { [[ $1 =~ ^([0-9a-f]{40}|[0-9a-f]{64})$ ]]; }

has_commit() { git cat-file -e "$1^{commit}" 2>/dev/null; }

# Empty if there is none.
policy_in() { git rev-parse --verify --quiet "$1:rein.toml"; }

check_commits() {
    case $EVENT in
        pull_request | merge_group) ;;
        *) stop "rein judges pull requests, but the event is \"$EVENT\". Use it with pull_request and merge_group" \
            "PR 을 판정하는 액션인데 이벤트가 다름: \"$EVENT\". pull_request 와 merge_group 에서 쓸 것" ;;
    esac
    is_commit "$BASE_SHA" && is_commit "$HEAD_SHA" ||
        stop "The event does not name the commits to judge: base \"$BASE_SHA\", head \"$HEAD_SHA\"" \
            "이벤트에 판정할 커밋이 없음: base \"$BASE_SHA\", head \"$HEAD_SHA\""
    base=$BASE_SHA
    case $PROFILE in
        full | fast) ;;
        *) stop "The profile can be full or fast: \"$PROFILE\"" "profile 에 쓸 수 있는 값은 full 과 fast: \"$PROFILE\"" ;;
    esac

    [ "$BASE_SHA" != "$HEAD_SHA" ] ||
        stop "The base and the head are the same commit, so there is nothing to judge: $HEAD_SHA" \
            "base 와 head 가 같은 커밋이라 판정할 것이 없음: $HEAD_SHA"
    case ${REIN_LANG:-} in
        '' | en | ko) ;;
        *) stop "The language can be en or ko: \"$REIN_LANG\"" "lang 에 쓸 수 있는 값은 en 과 ko: \"$REIN_LANG\"" ;;
    esac

    local there
    there=$(git rev-parse --verify HEAD) ||
        stop "There is no repository here to judge. Check it out like this" \
            "판정할 저장소가 없음. 이렇게 체크아웃할 것" "$checkout"
    # By default this is a merge that is in no branch, and that nobody will
    # ever have.
    [ "$there" = "$HEAD_SHA" ] ||
        stop "The commit here is $there, but the head of the pull request is $HEAD_SHA. Check out the head" \
            "여기 있는 커밋은 $there 인데 PR 의 head 는 다름: $HEAD_SHA. head 를 체크아웃할 것" "$checkout"
    head=$HEAD_SHA
    [ "$(git rev-parse --is-shallow-repository)" = false ] ||
        stop "The history is cut off, so nobody can tell what changed. Fetch all of it" \
            "이력이 잘려 있어 무엇이 바뀌었는지 알 수 없음. 전부 가져올 것" "$checkout"
    has_commit "$base" || GIT_TERMINAL_PROMPT=0 git fetch --quiet --no-tags origin "$base"
    has_commit "$base" ||
        stop "The base commit is not here and could not be fetched: $base" \
            "base 커밋이 없고 가져오지도 못함: $base" "$checkout"
}

# Sets `version`. Like rein with the rest of the policy: a pull request that
# changes rein.toml is judged by its own, any other one by the base.
choose_version() {
    local fork from text line value='' found=0
    fork=$(git merge-base "$base" "$head") ||
        stop "The head and the base have no commit in common" "head 와 base 에 공통 커밋이 없음"
    from=$head
    if [ "$(policy_in "$fork")" = "$(policy_in "$head")" ]; then from=$base; fi
    # The first pull request with rein also comes here, and differs.
    text=$(git show "$from:rein.toml") ||
        stop "There is no rein.toml in $from. \`rein init\` makes one" \
            "rein.toml 이 없음: $from. \`rein init\` 이 만듦"
    local key="^[[:space:]]*(rein|\"rein\"|'rein')[[:space:]]*="
    local exact="${key}[[:space:]]*[\"']=[[:space:]]*([0-9]+\\.[0-9]+\\.[0-9]+([+-][0-9A-Za-z.+-]+)?)[[:space:]]*[\"'][[:space:]]*(#.*)?\$"
    while IFS= read -r line; do
        # Tables come after the keys of the file itself.
        if [[ $line =~ ^[[:space:]]*\[ ]]; then break; fi
        if [[ $line =~ $key ]]; then
            found=$((found + 1))
            value=$line
        fi
    done <<<"$text"
    if [ "$found" -ne 1 ] || ! [[ $value =~ $exact ]]; then
        stop "rein.toml has to ask for one exact version, such as rein = \"=0.1.0\". It says: ${value%$'\r'}" \
            "rein.toml 에는 정확한 버전 하나가 있어야 함(예: rein = \"=0.1.0\"). 지금 값: ${value%$'\r'}"
    fi
    version=${BASH_REMATCH[2]}
}

install() {
    local signature=required
    if [ -n "${REIN_BASE_URL:-}" ]; then
        signature=
        local text
        text=$(say "rein comes from REIN_BASE_URL, so nobody has checked who built it: $REIN_BASE_URL" \
            "REIN_BASE_URL 에서 받으므로 누가 만들었는지 확인하지 않음: $REIN_BASE_URL")
        printf '::warning title=rein::%s\n' "$text"
        printf '%s\n\n' "$text" | summary
    fi
    GH_TOKEN=$token REIN_VERSION=$version REIN_INSTALL_DIR=$REIN_BIN_DIR REIN_SIGNATURE=$signature \
        sh "$here/install.sh" ||
        stop "rein $version could not be installed; the lines above say why" \
            "설치하지 못함: rein $version. 이유는 위에 있음"
}

judge() {
    local said code word
    said=$(mktemp "${TMPDIR:-/tmp}/rein-said.XXXXXX") ||
        stop "Could not make a temporary file" "임시 파일을 만들지 못함"
    "$REIN_BIN_DIR/rein" verify "$PROFILE" --mode commit --base "$base" 2>&1 | tee "$said"
    code=${PIPESTATUS[0]}
    case $code in
        0) word=$(say passed 통과) ;;
        1) word=$(say blocked 막힘) ;;
        3) word=$(say "could not decide" "판정할 수 없음") ;;
        *)
            code=2
            word=$(say "could not run" "실행하지 못함")
            ;;
    esac
    {
        printf '### rein %s: %s (%s)\n\n' "$version" "$word" "$code"
        printf -- '- base `%s`\n- head `%s`\n\n' "$base" "$head"
        # Indented, nothing in it can end the block. GitHub takes 1 MiB.
        head -c 500000 "$said" | sed 's/^/    /'
        printf '\n'
    } | summary
    rm -f "$said"
    finish "$code"
}

[ -n "${REIN_BIN_DIR:-}" ] || stop "REIN_BIN_DIR is not set" "REIN_BIN_DIR 이 없음"
check_commits
choose_version
install
judge
