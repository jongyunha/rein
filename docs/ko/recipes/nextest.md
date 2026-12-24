# Rust와 nextest

그대로 복사해서 쓸 수 있는 예시입니다. rein이 nextest를 따로 지원하는 것은 아니므로 앞으로의 호환성은
보장하지 않습니다. 다만 아래 `rein.toml`을 그대로 사용하는 작은 프로젝트를 Linux, macOS,
Windows의 CI에서 계속 판정하고 있습니다.

## 준비물

- PATH에 있는 `rein`([설치](../../../README.ko.md#설치)), `cargo`, `cargo-nextest`
- 커밋이 하나 이상 있는 `main` 브랜치와 통과하는 테스트
- git에 커밋한 `Cargo.lock`과 `.gitignore`의 `/target/`. 없으면 처음 실행할 때 생기는 파일 때문에
  소스가 바뀐 것으로 판단합니다.
- 결과를 파일로 저장하도록 설정한 `.config/nextest.toml`:

```toml
[profile.ci]
fail-fast = false

[profile.ci.junit]
path = "junit.xml"
```

## 시작하기

아래의 `rein.toml`을 저장하고, 나머지 파일은 rein으로 만드세요. 한국어로 사용하려면 저장할 때
`lang`을 `"ko"`로 바꾸세요. rein은 이 파일을 고치지 않으며, 파일에 이미 적힌 내용은 묻지
않습니다. `@you`는 자신의 계정으로 바꾸세요.

```sh
rein init --owner @you
```

이 파일에는 `[enforce]`가 없습니다. 판정과 리뷰가 없으면 서버가 병합을 막는다는 뜻입니다.
[GitHub](../github.md) 설정을 마칠 때까지는 `[enforce]`에 `server = false`를 적어 두세요.

간단한 `rein.toml`까지 rein으로 만들 수도 있습니다. 이 경우 nextest의 종료 코드와 건너뛴 테스트를 찾는
설정은 포함되지 않습니다.

```sh
rein init --test "cargo nextest run --profile ci" --test-results target/nextest/ci/junit.xml --human .config/nextest.toml --owner @you
```

## 전체 rein.toml

```toml
rein = "=0.1.1"
lang = "en"

[ownership]
human = [".config/nextest.toml"]

[[check]]
id = "rust:test"
program = "cargo"
args = ["nextest", "run", "--profile", "ci"]
kind = "test"
results = { junit = "target/nextest/ci/junit.xml" }
# 100: a test failed. Anything else is a build or tool error.
exit = { pass = [0], fail = [100], error = [] }
timeout = "10m"

[markers]
test_files = ["src/**/*.rs", "tests/**/*.rs"]
skip = ['#\[ignore\b', '#\[cfg_attr\(.*\bignore\b']
assertion = ['\bassert(_eq|_ne)?!', '\bpanic!']
comment = ["//", "/*…*/"]
```

## 주의할 점

- nextest는 `#[ignore]`가 붙은 테스트를 결과에 적지 않습니다. 이런 테스트는 `[markers]`로만 찾을 수
  있으므로, 테스트가 있는 폴더를 모두 `test_files`에 적으세요.
- 종료 코드 100은 테스트가 실패했다는 뜻입니다. 빌드에 실패하면 다른 코드로 끝나고, rein은 판정하지
  못했다는 뜻으로 2를 반환합니다.
- 테스트가 하나도 없으면 nextest는 4로 끝나고 rein은 2를 반환합니다.
- nextest는 문서 테스트를 실행하지 않습니다. `cargo test --doc`을 별도의 검사로 추가하세요.
- 워크스페이스에서는 `args`에 `--workspace`를 추가하세요. 추가하지 않으면 다른 크레이트의 테스트가
  빠집니다.
- `.config/nextest.toml`은 어떤 테스트를 실행할지 결정합니다. 그래서 사람이 리뷰해야 하는 파일로
  지정했습니다.
