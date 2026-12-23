# GitHub

내 컴퓨터에서 실행한 판정은 참고용일 뿐입니다. 이 문서에서는 `0`을 받지 못한 변경이 기본
브랜치에 병합되지 않도록 GitHub을 설정합니다.

## 준비물

- `rein.toml`: 기본 브랜치에 있거나, 같은 PR에 포함되어야 합니다. [시작하기](getting-started.md)를
  참고하세요.
- 정확한 rein 버전: `rein.toml`에 `rein = "=0.1.0"`처럼 적어야 합니다.
- 공개 저장소 또는 유료 플랜: 무료 플랜의 비공개 저장소에서는 ruleset과 코드 소유자(CODEOWNERS)의
  필수 리뷰를 사용할 수 없습니다.
- 에이전트용 계정: GitHub에서는 자신이 만든 PR을 승인할 수 없습니다. 사람이 에이전트의 PR을
  리뷰하고 승인하려면 에이전트에게 별도의 계정이 있어야 합니다.

## 설정하기

```sh
rein init --enforce github --owner @you
```

아래 파일 가운데 없는 것만 만듭니다. GitHub 설정은 바꾸지 않습니다.

| 파일 | 역할 |
|---|---|
| `.github/workflows/rein.yml` | 모든 PR을 판정합니다 |
| `.github/rein-ruleset.json` | 기본 브랜치를 보호하는 규칙입니다. GitHub에서 직접 가져와야 합니다 |
| `CODEOWNERS` | 리뷰할 사람을 지정합니다 |

1. 워크플로 파일에 표시된 위치에, 검사에 필요한 도구를 설치하는 단계를 추가하세요. pytest라면
   `- run: pipx install pytest`를 넣으면 됩니다. PR에서 바꿀 수 있는 스크립트는 이 위치에서
   실행하지 마세요.
2. 만든 파일을 병합하세요. 워크플로가 먼저 병합되어 있어야 필수 검사로 지정할 수 있습니다.
   `rein.toml`도 이번에 처음 만들었다면 모두 한 PR에 담으세요. `rein.toml`이 이미 기본 브랜치에
   있다면 PR을 둘로 나눠야 합니다. `CODEOWNERS`는 정책 파일이므로 먼저 따로 병합하고, `.github/`의
   파일은 계약과 함께 올리세요. 계약은 `rein contract new server --chore`로 만들고
   `covers = [".github/**"]`만 적으면 됩니다.
3. GitHub에서 Settings → Rules → Rulesets → New ruleset → Import a ruleset을 차례로 열고
   `.github/rein-ruleset.json`을 선택하세요.
4. `rein.toml`에 `server = false`가 있다면, 그 값만 `true`로 바꾸는 PR을 올리세요. 이제 판정이
   실제로 강제됩니다.

설정이 끝나면 계약 없이 코드를 바꾼 PR을 올려 확인해 보세요. `verdict` 검사가 실패하고 병합
버튼이 비활성화되어야 합니다.

## 혼자 쓰는 저장소

작업하는 계정이 하나뿐이면 PR을 승인해 줄 사람이 없습니다. 이럴 때는 필수 리뷰를 빼고
설정하세요.

```sh
rein init --enforce github --no-owner-review
```

판정은 그대로 필수입니다. 다만 검사를 삭제하는 것과 같은 정책 변경도 아무도 확인하지 않은 채
병합될 수 있습니다.

위의 4번은 건너뛰고 `server = false`를 유지하세요. `true`는 서버가 리뷰까지 요구한다는 뜻이어서,
rein이 리뷰할 사람을 지정한 CODEOWNERS를 요구하게 됩니다.

## ruleset의 내용

- 기본 브랜치는 PR로만 바꿀 수 있습니다. 관리자를 포함해 누구도 직접 push하거나, 브랜치를
  지우거나, 이력을 덮어쓸 수 없습니다.
- 최신 기본 브랜치를 반영한 상태에서 `verdict` 작업이 통과해야 합니다.
- 코드 소유자가 승인해야 하며, 새 커밋이 추가되면 다시 승인해야 합니다.

`verdict`는 항상 실행되어 `judge` 작업의 결과를 확인합니다. GitHub은 건너뛴 작업도 통과한 것으로
처리하기 때문에, `judge`를 직접 필수 검사로 지정하면 안 됩니다.

이 작업은 기본 브랜치로 향하는 PR에서만 `verdict`라는 이름을 사용합니다. GitHub은 검사 결과를
커밋에 저장하는데, 같은 커밋이 다른 브랜치로 향하는 PR에서 다른 정책으로 통과했을 수도 있기
때문입니다.

반드시 통과해야 하는 작업을 더 추가한다면 `verdict`의 `needs`에도 넣고, 결과를 함께 확인하도록
고치세요.

## 액션 직접 사용하기

기본 워크플로는 이 저장소의 액션을 사용합니다. 워크플로를 직접 작성한다면 다음 단계가 필요합니다.

```yaml
- uses: actions/checkout@v7
  with:
    ref: ${{ github.event.pull_request.head.sha || github.event.merge_group.head_sha }}
    fetch-depth: 0
    persist-credentials: false
- uses: jongyunha/rein@v0.1.0
```

`ref`와 `fetch-depth`는 반드시 지정하세요. 지정하지 않으면 GitHub이 임시로 만든 병합 커밋을, 그것도
마지막 하나만 가져옵니다. 이 경우 액션은 이유를 알려 주고 `2`로 끝납니다.
`persist-credentials: false`는 검사가 GitHub 토큰에 접근하지 못하게 합니다.

| 입력 | 의미 | 기본값 |
|---|---|---|
| `profile` | `full` 또는 `fast` | `full` |
| `lang` | `en` 또는 `ko` | `rein.toml`의 설정 |
| `base-url` | rein을 내려받을 미러 주소. 미러에 있는 체크섬은 확인하지만 서명은 확인하지 않습니다 | GitHub 릴리스 |

| 출력 | 의미 |
|---|---|
| `exit-code` | 명령줄에서와 같은 `0`, `1`, `2`, `3` |
| `base` | 비교 기준이 된 커밋 |
| `head` | 판정한 커밋 |

이 액션은 `pull_request`와 `merge_group` 이벤트에서 동작하며, 포크에서 올린 PR도 판정합니다.
판정에 사용할 rein 버전은 `rein.toml`에서 정합니다. 액션은 그 버전을 내려받아, 이 저장소에서 해당
버전으로 서명한 파일이 맞을 때만 실행합니다. `@` 뒤의 태그는 액션 자체의 버전일 뿐입니다.

## 남아 있는 허점

- PR에서 자신을 판정하는 워크플로를 고칠 수 있습니다. `.github/`를 리뷰하면 막을 수 있습니다.
  조직에서는 PR로 바꿀 수 없는 필수 워크플로를 조직 ruleset에 지정하는 방법도 있습니다. 저장소
  하나에서는 사용할 수 없는 기능입니다.
- ruleset은 이 워크플로뿐 아니라 GitHub Actions에서 만든 모든 `verdict` 결과를 인정합니다. 따라서
  브랜치를 push할 수 있는 사람은 다른 PR의 커밋에 `verdict`를 붙이는 워크플로를 추가할 수
  있습니다. 에이전트에게는 워크플로 쓰기 권한이 없는 토큰을 주거나, 포크에서 작업하게 하세요.
- 저장소 설정을 바꿀 수 있는 사람은 ruleset을 끌 수 있습니다. 에이전트에게 그런 권한이 있는
  계정이나 토큰을 주지 마세요.
- 에이전트가 사람의 계정을 사용하면 그 사람의 이름으로 PR을 승인할 수 있습니다.
- 급할 때 규칙을 우회하는 방법은 없습니다. 정책이 잘못되어 모든 PR이 막혔다면 정책만 고치는 PR을
  올리세요. 이 PR은 새 정책으로 판정합니다.

전체 내용은 [판정을 어디까지 믿을 수 있는지](../../templates/ko/TRUST.md)에 정리되어 있습니다.
