#!/bin/sh
# Installs rein: downloads the release for this system, compares it with its
# checksum, tries it, and only then puts it in place.
#
#   REIN_VERSION      such as 0.1.0; the latest release without it
#   REIN_INSTALL_DIR  ~/.local/bin without it
#   REIN_BASE_URL     a mirror of the releases on GitHub
#   REIN_SIGNATURE    "required": only run what the release workflow of rein has
#                     signed for REIN_VERSION; needs gh, and a token for it
#   REIN_LANG         en or ko
#
# Everything is in functions that the last line starts, so that a script of
# which only a part has arrived does nothing.

set -u

name=jongyunha/rein
repo=https://github.com/$name
tmp=
new=

# In English and in Korean.
say() {
    case ${REIN_LANG:-${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}} in
        ko*) printf '%s\n' "$2" ;;
        *) printf '%s\n' "$1" ;;
    esac
}

fail() {
    say "$1" "$2" >&2
    exit 1
}

clean_up() {
    if [ -n "$new" ]; then rm -f "$new"; fi
    if [ -n "$tmp" ]; then rm -rf "$tmp"; fi
}

# Sets `file`, the archive for this system, and `exe`, the program in it.
choose_file() {
    system=$(uname -s)
    cpu=$(uname -m)
    # A shell under Rosetta sees another processor than there is.
    if [ "$system" = Darwin ] && [ "$cpu" = x86_64 ] &&
        [ "$(sysctl -n sysctl.proc_translated 2>/dev/null)" = 1 ]; then
        cpu=arm64
    fi
    exe=rein
    case $system/$cpu in
        Linux/x86_64 | Linux/amd64) file=rein-x86_64-unknown-linux-musl.tar.gz ;;
        Linux/aarch64 | Linux/arm64) file=rein-aarch64-unknown-linux-musl.tar.gz ;;
        Darwin/x86_64) file=rein-x86_64-apple-darwin.tar.gz ;;
        Darwin/arm64) file=rein-aarch64-apple-darwin.tar.gz ;;
        # Windows on ARM runs programs for x64.
        MINGW*/x86_64 | MSYS*/x86_64 | MINGW*/aarch64 | MSYS*/aarch64)
            file=rein-x86_64-pc-windows-msvc.zip
            exe=rein.exe
            ;;
        *)
            build="cargo install --locked --git $repo --bin rein rein-cli"
            fail "There is no build of rein for $system $cpu. With Rust it can be made here: $build" \
                "이 시스템용 파일이 없음: $system $cpu. Rust 가 있으면 직접 만들 수 있음: $build"
            ;;
    esac
}

# Sets `from`, where the files of the release are.
choose_release() {
    base=${REIN_BASE_URL:-$repo/releases}
    case $base in
        https://* | file://*) ;;
        *) fail "REIN_BASE_URL has to begin with https://: $base" \
            "REIN_BASE_URL 은 https:// 로 시작해야 함: $base" ;;
    esac
    version=${REIN_VERSION:-}
    version=${version#v}
    # Not the latest one: whoever wrote "v$x" wanted a certain one.
    if [ -n "${REIN_VERSION:-}" ] && [ -z "$version" ]; then
        fail "This is no version: $REIN_VERSION" "버전이 아님: $REIN_VERSION"
    fi
    case $version in
        '') from=$base/latest/download ;;
        *[!0-9A-Za-z.+-]*) fail "This is no version: $version" "버전이 아님: $version" ;;
        *) from=$base/download/v$version ;;
    esac
    case ${REIN_SIGNATURE:-}/$version in
        /* | required/?*) ;;
        required/) fail "REIN_SIGNATURE needs a certain REIN_VERSION" \
            "REIN_SIGNATURE 를 쓰려면 REIN_VERSION 을 정해야 함" ;;
        *) fail "REIN_SIGNATURE can only be \"required\": $REIN_SIGNATURE" \
            "REIN_SIGNATURE 에 쓸 수 있는 값은 \"required\" 뿐임: $REIN_SIGNATURE" ;;
    esac
}

download() {
    if command -v curl >/dev/null; then
        curl --fail --silent --show-error --location --retry 3 --connect-timeout 20 \
            --proto '=https,file' --proto-redir '=https' --output "$tmp/$1" "$from/$1"
    elif command -v wget >/dev/null; then
        wget -q -O "$tmp/$1" "$from/$1"
    else
        fail "curl or wget is needed to download rein" "내려받으려면 curl 이나 wget 이 있어야 함"
    fi || fail "Could not download $from/$1" "내려받지 못함: $from/$1"
}

sum_of() {
    if command -v sha256sum >/dev/null; then
        sha256sum <"$1"
    elif command -v shasum >/dev/null; then
        shasum -a 256 <"$1"
    else
        fail "sha256sum or shasum is needed to check the download" \
            "받은 파일을 확인하려면 sha256sum 이나 shasum 이 있어야 함"
    fi
}

check_sum() {
    expected=$(awk -v file="$file" '$2 == file || $2 == "*" file { print $1 }' "$tmp/SHA256SUMS")
    case $expected in
        '' | *[!0-9a-f]*) fail "SHA256SUMS has no checksum of $file" "SHA256SUMS 에 체크섬이 없음: $file" ;;
    esac
    actual=$(sum_of "$tmp/$file") || exit 1
    if [ "${actual%% *}" != "$expected" ]; then
        fail "The checksum of $file is wrong, so it is not installed. Expected $expected, got ${actual%% *}" \
            "체크섬이 달라 설치하지 않음: $file. 맞는 값 $expected, 받은 값 ${actual%% *}"
    fi
}

# Before anything of the file is run. A signature of another version is none:
# whoever can exchange files could bring back an old mistake.
check_signature() {
    if [ -z "${REIN_SIGNATURE:-}" ]; then return; fi
    command -v gh >/dev/null ||
        fail "gh is needed to check the signature" "서명을 확인하려면 gh 가 있어야 함"
    gh attestation verify "$tmp/$file" --repo "$name" \
        --signer-workflow "$name/.github/workflows/release.yml" \
        --source-ref "refs/tags/v$version" --deny-self-hosted-runners </dev/null >&2 ||
        fail "The signature of $file could not be confirmed, so it is not installed" \
            "서명을 확인하지 못해 설치하지 않음: $file"
}

unpack() {
    case $file in
        # Windows has this one, and Git Bash may lack unzip.
        *.zip) "${SYSTEMROOT:-C:/Windows}/System32/tar.exe" -xf "$tmp/$file" -C "$tmp" "$exe" ;;
        *) tar -xzf "$tmp/$file" -C "$tmp" "$exe" ;;
    esac && [ -f "$tmp/$exe" ] || fail "Could not unpack $file" "풀지 못함: $file"
}

put_in_place() {
    dir=${REIN_INSTALL_DIR:-}
    if [ -z "$dir" ]; then
        if [ -z "${HOME:-}" ]; then
            fail "HOME is not set; name a folder with REIN_INSTALL_DIR" \
                "HOME 이 없음. REIN_INSTALL_DIR 로 폴더를 정할 것"
        fi
        dir=$HOME/.local/bin
    fi
    mkdir -p -- "$dir" && dir=$(CDPATH='' cd -- "$dir" && pwd) ||
        fail "Could not make the folder $dir" "폴더를 만들지 못함: $dir"
    if [ -d "$dir/$exe" ]; then
        fail "$dir/$exe is a folder" "폴더가 그 자리에 있음: $dir/$exe"
    fi
    # Beside the old one, so that the last step only changes a name. Files in
    # the temporary folder of some systems may not be run.
    new=$dir/.rein-new-$$-$exe
    cp "$tmp/$exe" "$new" && chmod 755 "$new" ||
        fail "Could not write to $dir" "쓰지 못함: $dir"
    shown=$("$new" --version </dev/null 2>&1) ||
        fail "The downloaded rein does not run here: $shown" "받은 rein 이 여기서 돌지 않음: $shown"
    # Without a version asked for, any one is right. The commit may follow it.
    case $version/$shown in
        "$version/rein $version" | "$version/rein $version ("*")" | "/rein "[0-9]*) ;;
        *) fail "The downloaded file is not the rein asked for: $shown" "받은 파일이 찾던 rein 이 아님: $shown" ;;
    esac
    mv -f "$new" "$dir/$exe" ||
        fail "Could not replace $dir/$exe; is it running?" "바꾸지 못함(돌고 있는지 볼 것): $dir/$exe"
    new=
}

# As one word for a shell, whatever is in it.
quoted() {
    printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"
}

tell() {
    say "Installed $shown: $dir/$exe" "설치함: $shown, $dir/$exe"
    if [ -n "${REIN_SIGNATURE:-}" ]; then
        say "It is signed by the release workflow of $name" "릴리스 워크플로의 서명을 확인함: $name"
    else
        say "The checksum finds a broken download, not a forged one. To check who built it:" \
            "체크섬은 깨진 파일만 찾고 바꿔치기는 찾지 못함. 누가 만들었는지 확인하는 명령:"
        printf '  %s\n' "gh attestation verify $(quoted "$dir/$exe") --repo $name"
    fi
    found=$(command -v rein)
    if [ -z "$found" ]; then
        say "The folder is not on PATH. Add this line to the settings of your shell:" \
            "이 폴더가 PATH 에 없음. 셸 설정 파일에 넣을 줄:"
        printf '  %s\n' "export PATH=$(quoted "$dir"):\"\$PATH\""
    elif [ "$found" != "$dir/$exe" ] && ! cmp -s "$found" "$dir/$exe" 2>/dev/null; then
        say "But \`rein\` starts another program: $found. Put $dir before its folder in PATH, or git hooks will call that one" \
            "그런데 \`rein\` 이 부르는 것은 다른 프로그램임: $found. PATH 에서 앞에 둘 폴더: $dir. 그대로 두면 git 훅이 그 프로그램을 부름"
    fi
}

main() {
    trap clean_up EXIT
    trap 'exit 1' HUP INT TERM
    choose_file
    choose_release
    tmp=$(mktemp -d "${TMPDIR:-/tmp}/rein-install.XXXXXX") ||
        fail "Could not make a temporary folder" "임시 폴더를 만들지 못함"
    download SHA256SUMS
    download "$file"
    check_sum
    check_signature
    unpack
    put_in_place
    tell
}

main
