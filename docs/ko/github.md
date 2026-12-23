# GitHub

자기 컴퓨터에서 한 판정은 조언이다. 여기서는 그것을 조건으로 만든다. `0` 없이는
아무것도 기본 브랜치에 들어가지 못한다.

## 필요한 것

- 기본 브랜치나 같은 PR 에 있는 `rein.toml`: [시작하기](getting-started.md) 를 본다.
- 그 안의 정확한 버전. 예를 들어 `rein = "=0.1.0"`.
- 공개 저장소이거나 유료 플랜. 무료 플랜의 비공개 저장소에서는 GitHub 의 ruleset 과
  주인(CODEOWNERS)의 필수 리뷰를 쓸 수 없다.
- 사람이 에이전트의 일을 리뷰하려면 에이전트용으로 따로 만든 계정. GitHub 에서는 자기
  PR 을 승인할 수 없다.

## 설정하기

```sh
rein init --enforce github --owner @you
```

없는 파일만 세 개까지 만들고, GitHub 의 설정은 바꾸지 않는다:

| 파일 | 하는 일 |
|---|---|
| `.github/workflows/rein.yml` | 모든 PR 을 판정한다 |
| `.github/rein-ruleset.json` | 기본 브랜치의 규칙. 직접 가져온다 |
| `CODEOWNERS` | 누가 리뷰하는지 말한다 |

1. 워크플로에 표시된 자리에서 검사에 필요한 도구를 설치한다. pytest 라면
   `- run: pipx install pytest` 다. PR 이 바꿀 수 있는 것은 거기서 실행하지 않는다.
2. 이 파일들을 병합한다. 워크플로가 먼저 있어야 필수로 할 수 있다. `rein.toml` 도 새로
   만든 것이면 모두 한 PR 에 넣는다. 이미 기본 브랜치에 있으면 둘로 나눈다.
   `CODEOWNERS` 는 정책이므로 그것만 먼저 병합하고, `.github/` 의 파일은 계약과 함께
   낸다. `rein contract new server --chore` 로 만들고 `covers = [".github/**"]` 만
   적으면 된다.
3. GitHub 에서 Settings → Rules → Rulesets → New ruleset → Import a ruleset 을 열고
   `.github/rein-ruleset.json` 을 고른다.
4. `rein.toml` 에 `server = false` 라고 적혀 있으면 그것만 담은 PR 로 `true` 로 바꾼다.
   이때부터 실제로 강제된다.

시험해 본다. 계약 없이 코드를 바꾼 PR 을 연다. `verdict` 검사가 실패하고 병합 단추가
잠겨 있어야 한다.

## 혼자 쓴다면

저장소에서 일하는 계정이 하나뿐이면 아무도 승인할 수 없다. 그럴 때는 리뷰를 뺀다:

```sh
rein init --enforce github --no-owner-review
```

판정은 그대로 필수다. 하지만 검사를 없애는 것 같은 정책 변경도 아무도 보지 않은 채
병합될 수 있다.

위의 4번은 건너뛰고 `server = false` 로 둔다. `true` 는 서버가 리뷰까지 요구한다는
뜻이라, rein 이 리뷰할 사람을 적은 CODEOWNERS 를 요구하게 된다.

## ruleset 이 정하는 것

- 기본 브랜치는 PR 로만 바뀐다. 직접 push 하거나, 지우거나, 이력을 고쳐 쓸 수 없다.
  관리자를 포함해 예외인 사람이 없다.
- `verdict` 작업이 최신 기본 브랜치 위에서 통과해야 한다.
- 주인이 승인해야 하고, 새 커밋이 오면 다시 승인해야 한다.

`verdict` 는 언제나 돌면서 `judge` 의 결과를 본다. `judge` 를 직접 필수로 하면, GitHub 은
건너뛴 작업을 통과로 센다.

이 작업은 기본 브랜치로 가는 PR 에서만 `verdict` 라는 이름을 쓴다. GitHub 은 결과를
커밋에 붙여 두는데, 같은 커밋이 다른 브랜치로 가는 PR 에서 다른 정책으로 통과했을 수도
있기 때문이다.

꼭 통과해야 하는 작업을 더 만들면 `verdict` 의 `needs` 에 적고, 그 결과도 거기서 본다.

## 액션

워크플로는 이 저장소의 액션을 부른다. 직접 만든 워크플로에서는 이 단계들이 필요하다:

```yaml
- uses: actions/checkout@v7
  with:
    ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}
    fetch-depth: 0
    persist-credentials: false
- uses: jongyunha/rein@v0.1.0
```

`ref` 와 `fetch-depth` 는 꼭 필요하다. GitHub 은 아무도 쓰지 않은 병합 커밋을, 그것도
마지막 커밋만 가져오기 때문이다. 없으면 액션은 `2` 로 끝나고 그렇다고 말한다.
`persist-credentials: false` 는 검사가 GitHub 토큰에 손대지 못하게 한다.

| 입력 | 뜻 | 기본값 |
|---|---|---|
| `profile` | `full` 또는 `fast` | `full` |
| `lang` | `en` 또는 `ko` | `rein.toml` 의 것 |
| `base-url` | rein 을 받을 미러. 거기 있는 체크섬과 견주지만 서명한 사람은 없다 | GitHub 의 릴리스 |

| 출력 | 뜻 |
|---|---|
| `exit-code` | 다른 곳과 같은 `0`, `1`, `2`, `3` |
| `base` | 변경을 견준 커밋 |
| `head` | 판정한 커밋 |

`pull_request` 와 `merge_group` 이벤트에서 돌고, 포크에서 온 PR 도 판정한다. 어떤 버전의
rein 이 판정할지는 `rein.toml` 이 정한다. 액션은 그 버전을 내려받아, 이 저장소가 그
버전으로 서명한 것일 때만 실행한다. `@` 뒤의 태그는 액션만 고른다.

## 남는 구멍

- PR 이 자기를 판정하는 워크플로를 고칠 수 있다. `.github/` 의 리뷰가 이것을 막는다.
  조직이라면 PR 이 바꿀 수 없는 워크플로를 조직의 ruleset 에서 필수로 할 수도 있다(필수
  워크플로). 저장소 하나에서는 할 수 없다.
- ruleset 은 이 워크플로가 낸 것만이 아니라 GitHub Actions 가 낸 `verdict` 를 모두
  받아들인다. 브랜치를 push 할 수 있으면, 다른 PR 의 커밋에 그것을 붙이는 워크플로를
  들여올 수 있다. 에이전트에게는 워크플로를 쓸 수 없는 토큰을 주거나, 포크에서 일하게
  한다.
- 저장소의 설정을 바꿀 수 있으면 ruleset 을 끌 수 있다. 에이전트에게는 그런 계정이나
  토큰을 주지 않는다.
- 에이전트가 사람의 계정을 쓰면 그 사람의 이름으로 승인할 수 있다.
- 급할 때 규칙을 비켜 갈 길은 없다. 정책이 깨져 모두가 막히면, 정책만 고치는 PR 을
  새 정책으로 판정한다.

모두 적은 것은 [판정을 어디까지 믿을 수 있는지](../../templates/ko/TRUST.md) 에 있다.
