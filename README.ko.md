[English](README.md)

# rein

코딩 에이전트는 일을 다 마쳤다고 말합니다. rein은 그 말이 맞는지 확인합니다.

rein은 명령줄에서 쓰는 단일 실행 파일입니다. 저장소에 정해 둔 검사를 실행하고, 변경 내용이
미리 합의한 계약을 지켰는지 확인한 뒤, 결과를 종료 코드로 알려 줍니다. 특정 언어나 도구에
의존하지 않으며, 테스트 결과를 JUnit XML로 내보낼 수 있으면 어떤 도구와도 함께 쓸 수 있습니다.

## 무엇을 막아 주나요

- **합의하지 않은 변경.** 모든 변경에는 계약이 있어야 합니다. 계약은 변경 후에 무엇이
  참이어야 하는지 적은 짧은 파일입니다.
- **증명되지 않은 기준.** 계약의 기준마다 이번에 실행해서 통과한 테스트가 있어야 합니다.
- **약해진 테스트.** 새로 건너뛴 테스트가 있거나 테스트가 한꺼번에 많이 사라지면 막습니다.
- **새로 무시한 린트 경고.** 린터가 SARIF 파일을 만들 수 있을 때 확인합니다.
- **자신을 판정하는 규칙까지 고치는 변경.** `rein.toml`, `rules.md`, CODEOWNERS, 기준선은
  별도의 PR로만 바꿀 수 있습니다. 도구 설정이 바뀌면 리뷰어에게 알려 줍니다.
- **아무것도 증명하지 못하는 결과.** 이전 실행에서 남은 결과 파일, 테스트가 하나도 실행되지
  않은 경우, 제한 시간을 넘긴 검사가 여기에 해당합니다.

| 종료 코드 | 의미 |
|---|---|
| `0` | 통과 |
| `1` | 규칙 위반 |
| `2` | 명령이나 도구에 문제가 있어 판정하지 못함 |
| `3` | 판정할 근거가 부족함(예: 실행된 테스트가 없음) |

rein은 정직하지만 실수할 수 있는 에이전트를 위한 도구입니다. 작정하고 속이려는 에이전트까지
막지는 못합니다. `0`을 믿기 전에 [판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md)
꼭 읽어 보세요.

## 설치

아직 정식 릴리스가 없습니다. v0.1.0이 나오기 전에는 Rust로 직접 빌드해서 설치하세요.

```sh
cargo install --locked --git https://github.com/jongyunha/rein --bin rein rein-cli
```

아래의 설치 방법과 GitHub 액션은 v0.1.0 릴리스 이후에 사용할 수 있습니다.

Linux와 macOS:

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | sh
```

Windows(PowerShell):

```powershell
irm https://github.com/jongyunha/rein/releases/latest/download/install.ps1 | iex
```

Rust로 소스에서 빌드:

```sh
cargo install --locked --git https://github.com/jongyunha/rein --tag v0.1.0 --bin rein rein-cli
```

설치 스크립트는 내려받은 파일의 체크섬을 확인합니다. 셸 설정은 건드리지 않으며, 설치 폴더가
PATH에 없으면 어떻게 해야 하는지 알려 줍니다. 파일을 누가 빌드했는지까지 확인하려면
[GitHub CLI](https://cli.github.com)를 설치하고 로그인한 다음 아래 명령을 실행하세요.

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | REIN_VERSION=0.1.0 REIN_SIGNATURE=required sh
```

`cargo install rein`을 실행하면 이름만 같은 다른 프로그램이 설치되니 주의하세요.

## 시작하기

커밋이 하나 이상 있고 테스트가 통과하는 git 저장소에서 실행하세요.

```sh
rein init
```

테스트를 실행하는 명령과 결과 파일의 위치를 물어봅니다. 답하면 테스트를 한 번 실행해 본 뒤
`rein.toml`과, 에이전트와 사람을 위한 안내 파일을 만듭니다. 내용을 확인하고 커밋하세요.
그다음부터는 이렇게 사용합니다.

```sh
git switch -c my-change
rein contract new my-change
rein verify full
```

계약이 아직 비어 있어서 마지막 명령은 `1`로 끝납니다. 여기서 어떻게 이어 가는지는
[시작하기](docs/ko/getting-started.md)에서 작은 예제로 설명합니다. 10분 정도면 따라 해 볼 수
있습니다.

## 문서

- [시작하기](docs/ko/getting-started.md): 빈 폴더에서 시작해 첫 `0`을 받기까지
- [계약](docs/ko/contracts.md): 계약을 쓰는 방법, 기준이 필요 없는 경우
- [설정](docs/ko/configuration.md): `rein.toml`의 모든 항목
- [GitHub](docs/ko/github.md): 판정을 통과해야만 병합되도록 설정하기
- 도구별 예시: [Gradle](docs/ko/recipes/gradle.md)(Kotest, JUnit),
  [nextest](docs/ko/recipes/nextest.md), [pytest](docs/ko/recipes/pytest.md)
- [판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md): rein이 확인하지 못하는 것
- [기여하기](CONTRIBUTING.ko.md): 개발 방법과 취약점 신고

rein의 메시지는 한국어와 영어로 볼 수 있습니다. `--lang ko` 옵션이나 `REIN_LANG=ko` 환경
변수를 쓰거나, `rein.toml`에 `lang = "ko"`를 적으세요.

## 라이선스

[Apache-2.0](LICENSE)
