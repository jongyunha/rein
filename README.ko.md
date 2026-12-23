[English](README.md)

# rein

코딩 에이전트는 다 됐다고 말한다. 정말 그런지는 rein 이 확인한다.

rein 은 명령줄 프로그램 하나다. 저장소의 검사를 돌리고, 변경을 미리 정한 약속과
견주고, 종료 코드로 답한다. 특정 언어나 도구에 매이지 않는다. 테스트 결과를 JUnit
XML 로 쓸 수 있는 도구라면 무엇과도 함께 쓸 수 있다.

## 무엇을 막나

- 약속하지 않은 변경. 모든 변경은 계약에 속한다. 계약은 무엇이 참이어야 하는지
  적은 짧은 파일이다.
- 그 계약의 기준 가운데, 방금 실행해서 통과한 테스트가 없는 것.
- 새로 건너뛴 테스트와, 테스트를 많이 잃는 변경.
- 새로 억제한 린트 결과(린터가 SARIF 를 쓸 때).
- 자기를 판정할 규칙까지 고치는 변경. `rein.toml`, `rules.md`, CODEOWNERS, 기준선은
  따로 PR 을 낸다. 도구의 설정이 바뀌면 리뷰어에게 알린다.
- 아무것도 증명하지 못하는 결과: 지난 실행이 남긴 파일, 하나도 돌지 않은 테스트,
  시간을 넘긴 검사.

| 종료 코드 | 뜻 |
|---|---|
| `0` | 통과 |
| `1` | 규칙을 어겼다 |
| `2` | 호출이나 도구가 잘못돼서 아무것도 판정하지 못했다 |
| `3` | 판정할 수 없다. 예를 들어 테스트가 하나도 돌지 않았다 |

rein 은 정직하지만 실수하는 에이전트를 막는다. 속이려는 에이전트는 막지 못한다.
`0` 을 믿기 전에 [판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md) 읽는다.

## 설치

아직 릴리스가 없다. v0.1.0 이 나올 때까지는 Rust 로 설치하는 이 방법만 된다:

```sh
cargo install --locked --git https://github.com/jongyunha/rein --bin rein rein-cli
```

아래 방법과 GitHub 액션은 릴리스가 나온 뒤에 쓸 수 있다.

Linux 와 macOS:

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | sh
```

Windows 의 PowerShell:

```powershell
irm https://github.com/jongyunha/rein/releases/latest/download/install.ps1 | iex
```

Rust 로 소스에서 만들 수도 있다:

```sh
cargo install --locked --git https://github.com/jongyunha/rein --tag v0.1.0 --bin rein rein-cli
```

설치 스크립트는 받은 파일을 체크섬과 견준다. 셸 설정은 고치지 않고, 설치한 폴더가
PATH 에 없으면 할 일을 알려 준다. 누가 만든 파일인지까지 확인하려면
[GitHub CLI](https://cli.github.com) 를 설치하고 로그인한 뒤 이렇게 한다:

```sh
curl -fsSL https://github.com/jongyunha/rein/releases/latest/download/install.sh | REIN_VERSION=0.1.0 REIN_SIGNATURE=required sh
```

`cargo install rein` 은 이름만 같은 다른 프로그램을 설치한다.

## 시작

커밋이 하나 이상 있고 테스트가 통과하는 git 저장소에서:

```sh
rein init
```

어떤 명령이 테스트를 돌리고 결과가 어디에 있는지 묻는다. 그 명령을 한 번 돌린 뒤
`rein.toml` 과, 에이전트와 사람이 읽을 파일 몇 개를 쓴다. 읽어 보고 커밋한다. 그
다음부터는:

```sh
git switch -c my-change
rein contract new my-change
rein verify full
```

계약이 아직 비어 있으므로 마지막 명령은 `1` 로 끝난다.
[시작하기](docs/ko/getting-started.md) 가 여기서부터 작은 예제로 이어진다. 10분쯤
걸린다.

## 문서

- [시작하기](docs/ko/getting-started.md): 빈 폴더에서 첫 `0` 까지.
- [계약](docs/ko/contracts.md): 쓰는 법과, 기준이 필요 없을 때.
- [설정](docs/ko/configuration.md): `rein.toml` 의 모든 키.
- [GitHub](docs/ko/github.md): 판정 없이는 병합되지 않게 하기.
- [nextest](docs/ko/recipes/nextest.md) 와
  [pytest](docs/ko/recipes/pytest.md) 예시.
- [판정을 어디까지 믿을 수 있는지](templates/ko/TRUST.md), rein 이 보지 못하는
  것까지.
- [기여하기](CONTRIBUTING.ko.md), 취약점을 알리는 곳도 여기에 있다.

rein 은 한국어와 영어로 말한다: `--lang ko`, `REIN_LANG=ko`, 또는 `rein.toml` 의
`lang = "ko"`.

## 라이선스

[Apache-2.0](LICENSE)
