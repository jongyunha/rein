[English](CONTRIBUTING.md)

# 기여하기

도와주셔서 고맙습니다. 이슈, PR, 커밋 메시지, 코드 주석은 영어로 작성합니다. 사용자에게
보이는 메시지와 문서는 영어와 한국어로 제공합니다. 둘 중 하나를 쓰기 어렵다면 PR에 적어
주세요. 다른 사람이 도와드립니다. 계약은 어느 언어로 써도 됩니다.

## 취약점 신고

취약점은 이슈로 올리지 말고
[비공개 신고 양식](https://github.com/jongyunha/rein/security/advisories/new)으로 알려
주세요. 다른 코드로 끝나야 할 판정을 `0`으로 끝나게 만드는 방법도 취약점으로 봅니다. 단,
[판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md)에 이미 적혀 있는 것은 제외합니다.

## 빌드와 테스트

`cargo-nextest`와 `rustup`이 필요합니다. Rust 버전은 `rust-toolchain.toml`에 맞춰 `rustup`이
자동으로 선택합니다.

```sh
cargo build --bin rein
cargo nextest run --workspace
cargo clippy --workspace --all-targets -- -D warnings
```

테스트가 git을 비롯한 작은 프로그램을 많이 실행하기 때문에 몇 분 정도 걸립니다.

## 변경하기

1. 간단한 수정이 아니라면 먼저 이슈를 열어 주세요.
2. 이 저장소에서도 모든 변경에 계약이 필요합니다. 작업 방법은 [AGENTS.md](AGENTS.md)에 있으며,
   에이전트와 사람 모두에게 적용됩니다. 계약이 무엇인지는 [계약](docs/ko/contracts.md) 문서를
   참고하세요.
3. 테스트를 먼저 작성하고, 실패하는 것을 확인하세요. 변경을 막는 규칙을 추가한다면 `redteam/`에
   사례도 추가해야 합니다.
4. 방금 빌드한 rein으로 변경을 판정하세요.

```sh
target/debug/rein verify full
target/debug/rein redteam
```

rein은 특정 언어나 도구를 알지 못하며, 앞으로도 이 원칙을 지킵니다. 다른 도구의 사용 예시는
언제든 환영합니다. `docs/en/recipes/`와 `docs/ko/recipes/`에 추가해 주세요.

## 버전 올리기

다른 저장소는 `rein = "=…"`로 rein의 버전을 고정합니다. 판정이 다른 두 빌드의 버전이 같으면
고정해도 소용이 없습니다. 새 설정 키, 명령, 옵션을 추가하거나 판정이 달라지는 경우처럼, 버전을
고정한 저장소가 요구하고 싶어 할 변경마다 버전을 올려 주세요. 변경은 정책이 요구하는 버전으로
판정하므로 PR 두 개로 나눠야 합니다.

1. `Cargo.toml`의 버전을 올리고 `Cargo.lock`, `fixtures/`, `redteam/`, 문서도 함께 맞춥니다.
   빠진 곳은 테스트가 알려 줍니다. 기능을 바꾸는 PR에서 같이 올려도 됩니다.
2. `rein.toml`의 버전만 올립니다. 첫 PR을 병합한 직후에 진행하세요. 그 전까지는 rein이 다른
   변경을 판정하지 않습니다.

그다음 사람이 커밋에 태그를 달면 릴리스 초안이 만들어집니다.

## 두 언어 맞추기

프로그램 메시지는 `i18n/en`과 `i18n/ko`에 있습니다. 한쪽에 빠진 메시지가 있으면 테스트가
실패합니다. 문서는 `docs/en`과 `docs/ko`에 있거나, `README.md`와 `README.ko.md`처럼 나란히
있습니다. 두 문서의 제목 구조와 코드는 같아야 합니다. 양쪽을 모두 고친 다음에는 아래 명령을
실행하세요.

```sh
cargo xtask docs --update
```

새 문서를 추가했다면 `cargo xtask docs --update docs/en/new-page.md`처럼 이름을 한 번 지정해
주세요. 영어 문서만 먼저 바뀐 경우 검사에서는 경고만 나오지만, 두 문서가 맞기 전에는 릴리스할
수 없습니다.
