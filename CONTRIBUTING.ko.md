[English](CONTRIBUTING.md)

# 기여하기

도와줘서 고맙다. 이슈, PR, 커밋 메시지, 코드 주석은 영어로 쓴다. rein 이 사람에게
보여 주는 글은 영어와 한국어로 쓴다. 한쪽을 모르면 PR 에 그렇다고 적는다. 다른 사람이
돕는다. 계약은 어느 쪽 언어로 써도 된다.

## 취약점을 알린다

이슈로 올리지 않는다.
[비공개 양식](https://github.com/jongyunha/rein/security/advisories/new) 을 쓴다. 다른
코드로 끝나야 할 것이 `0` 으로 끝나게 하는 길도 취약점이다. 다만
[판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md) 에 이미 적힌 것은 아니다.

## 빌드하고 테스트한다

`rust-toolchain.toml` 의 버전을 골라 주는 `rustup` 과 `cargo-nextest` 가 필요하다:

```sh
cargo build --bin rein
cargo nextest run --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

테스트는 git 과 작은 프로그램을 많이 띄우므로 몇 분 걸린다.

## 고친다

1. 작은 수정이 아니면 이슈부터 연다.
2. 여기서도 모든 변경은 계약에 속한다. 일하는 법은 [AGENTS.md](AGENTS.md) 에 있고
   에이전트와 사람 모두에게 해당한다. 계약이 무엇인지는
   [계약](docs/ko/contracts.md) 이 설명한다.
3. 테스트를 먼저 쓰고 실패하는 것을 본다. 막는 규칙이라면 `redteam/` 에 사례도 있어야
   한다.
4. rein 에게 묻는다. 방금 빌드한 프로그램으로 자기 자신을 판정한다:

```sh
target/debug/rein verify full
target/debug/rein redteam
```

rein 은 언어도 도구도 모르고, 앞으로도 그렇다. 다른 도구의 예시는
`docs/en/recipes/` 와 `docs/ko/recipes/` 에 더해 주면 좋다.

## 두 언어를 맞춘다

프로그램의 글은 `i18n/en` 과 `i18n/ko` 에 있다. 한쪽에 빠진 글이 있으면 테스트가
실패한다. 문서는 `docs/en` 과 `docs/ko` 에 있거나, `README.md` 와 `README.ko.md` 처럼
나란히 있다. 제목의 구조와 코드가 같아야 한다. 둘 다 고쳤으면:

```sh
cargo xtask docs --update
```

새 문서는 이름을 한 번 적어 준다: `cargo xtask docs --update docs/en/new-page.md`. 영어
문서만 앞서 있으면 검사는 경고만 하지만, 둘이 맞을 때까지 릴리스는 나가지 않는다.
