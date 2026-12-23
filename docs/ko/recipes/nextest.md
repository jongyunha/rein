# Rust 와 nextest

복사해서 쓰는 예시이고 호환성을 약속하지 않는다. rein 은 nextest 를 모른다.
아래 `rein.toml` 을 그대로 쓰는 작은 프로젝트를 CI 가 Linux, macOS, Windows 에서
판정한다.

## 필요한 것

- PATH 에 있는 `rein`([설치](../../../README.ko.md#설치)), `cargo`, `cargo-nextest`.
- `main` 에 커밋 하나 이상, 그리고 통과하는 테스트.
- git 에 커밋한 `Cargo.lock` 과, `.gitignore` 의 `/target/`. 없으면 첫 실행이
  소스를 바꾼 것으로 보인다.
- nextest 가 결과를 파일로 쓰게 하는 `.config/nextest.toml`:

```toml
[profile.ci]
fail-fast = false

[profile.ci.junit]
path = "junit.xml"
```

## 시작하기

아래의 `rein.toml` 을 저장하고 나머지는 rein 이 만들게 한다. 한국어로 쓰려면
저장할 때 `lang` 을 `"ko"` 로 바꾼다. rein 은 그 파일을 그대로 두고, 거기 적힌 것은
묻지 않는다. 계정은 자기 것으로 적는다:

```sh
rein init --owner @you
```

이 파일에는 `[enforce]` 가 없다. 판정과 리뷰가 없으면 서버가 병합을 거절한다는
뜻이다. [GitHub](../github.md) 의 설정을 마칠 때까지는 `[enforce]` 에
`server = false` 를 적어 둔다.

간단한 `rein.toml` 까지 rein 이 쓰게 할 수도 있다. 그러면 nextest 의 종료 코드와
건너뛰기 표지는 들어가지 않는다:

```sh
rein init --test "cargo nextest run --profile ci" --test-results target/nextest/ci/junit.xml --human .config/nextest.toml --owner @you
```

## 다 갖춘 rein.toml

```toml
rein = "=0.1.0"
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

## 조심할 것

- nextest 는 `#[ignore]` 가 붙은 테스트를 결과에 적지 않는다. `[markers]` 만
  그것을 보므로, 테스트가 있는 폴더를 모두 `test_files` 에 적는다.
- 종료 코드 100 은 테스트가 실패했다는 뜻이다. 빌드가 실패하면 다른 코드로
  끝나고, rein 은 2 로 답한다. 아무것도 판정하지 못했다는 뜻이다.
- 테스트가 하나도 없으면 nextest 는 4 로 끝나고 rein 은 2 로 답한다.
- nextest 는 문서 테스트를 돌리지 않는다. 검사를 따로 둔다: `cargo test --doc`.
- 워크스페이스라면 `args` 에 `--workspace` 를 더한다. 없으면 다른 크레이트의
  테스트가 빠진다.
- `.config/nextest.toml` 은 어떤 테스트가 돌지 정한다. 그래서 사람이 소유한다.
