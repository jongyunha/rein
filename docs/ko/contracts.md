# 계약

계약은 변경한 뒤에 무엇이 참이어야 하는지 적은 문서입니다. 코드보다 먼저 쓰거나 코드와 함께
작성하고, 저장소에 보관합니다. 계약에 속하지 않은 변경은 rein의 판정을 통과할 수 없습니다.

## 계약 작성하기

```sh
rein contract new login-lockout
```

`contracts/login-lockout/` 폴더에 파일이 두 개 생깁니다. `spec.md`에는 무엇이, 누구를 위해, 왜
바뀌는지 자유롭게 적습니다. rein이 읽는 파일은 `acceptance.toml`입니다. 기준의 내용은 한국어로
써도 됩니다.

```toml
kind = "feature"
status = "active"
covers = ["src/auth/**", "tests/auth/**"]

[[criterion]]
id = "AC-001"
kind = "ensures"
text = "After 5 wrong passwords the account is locked for 15 minutes"
verify = "test"

[[criterion]]
id = "AC-002"
kind = "invariant"
text = "The page never says whether the account exists"
verify = "test"
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `kind` | `feature`, 또는 동작이 바뀌지 않는 작업이면 `chore` | 필수 |
| `status` | `active` 또는 `closed`. 닫힌 계약에는 새 변경을 연결할 수 없습니다 | `active` |
| `covers` | 이 계약으로 고칠 수 있는 파일의 [패턴](configuration.md#패턴) | 필수 |
| `criterion` | 참이어야 하는 기준. `feature`에는 하나 이상 필요합니다 | 없음 |

기준마다 `AC-001` 같은 `id`와 내용을 적는 `text`가 있습니다. `kind`는 사람이 읽기 쉽도록 나눈
구분입니다. 미리 갖춰야 하는 조건은 `requires`, 작업이 끝난 뒤에 참인 것은 `ensures`, 항상 참인
것은 `invariant`입니다. `verify`에는 보통 `test`를 쓰고, 사람만 확인할 수 있는 기준에는 `manual`을
씁니다. `manual` 기준은 리뷰어에게 보여 주기만 하고 판정을 막지는 않습니다.

기준을 다 썼으면, 모든 기준을 만족하면서 가장 적게 일하는 프로그램을 상상해 보세요. 그
프로그램으로 충분하지 않다면 빠진 기준이 있는 것입니다.

## 테스트 연결하기

`verify = "test"`인 기준마다 이번에 실행해서 통과한 테스트가 있어야 합니다. 테스트에는
`<contract>::<criterion>` 형식으로 기준을 적습니다. 위의 예시라면 `login-lockout::AC-001`입니다.

- 테스트 이름에 넣습니다. 대소문자는 구분하지 않고, `_`와 `-`는 같은 것으로 봅니다. 결과에 모듈
  이름까지 나오는 도구라면 `login_lockout` 모듈의 `ac_001_locks_after_five` 함수도 인정됩니다.
- 이름에 넣을 수 없으면 JUnit 파일에서 그 테스트의 `rein-criterion` 속성에 적습니다. pytest에서는
  `record_property("rein-criterion", "login-lockout::AC-001")`을 사용하세요.
- `rein schema test-results` 형식으로 결과를 만드는 도구라면 `criteria` 필드에 적습니다.

`AC-001`만 적으면 인정되지 않습니다. 다른 계약의 테스트일 수도 있기 때문입니다.

연결된 계약과 아직 충족하지 못한 기준은 `rein contract status`로 볼 수 있습니다.

## 변경 범위

rein은 브랜치가 기본 브랜치에서 갈라진 커밋과 현재 상태를 비교합니다. 기본 브랜치는 `origin`의
기본 브랜치이며, `origin`이 없으면 로컬의 `main`이나 `master`를 사용합니다. 비교 대상을 바꾸려면
`--base <ref>`를 지정하세요.

따라서 작업할 때는 브랜치를 따로 만들어야 합니다. `origin` 없이 `main`에 바로 커밋하면 비교할
차이가 없습니다. 이때 rein은 판정할 변경이 없다고 알려 주고 `0`으로 끝납니다.

## 변경에 계약 연결하기

| 상황 | 할 일 |
|---|---|
| 이번 변경에서 새로 만든 계약 | 자동으로 연결되므로 할 일이 없습니다 |
| 이미 병합된 계약 | 커밋 메시지의 마지막 문단에 `Rein-Contract: login-lockout`을 적습니다 |
| 이미 병합된 계약이고 아직 커밋하기 전 | `rein verify fast --contract login-lockout`을 실행합니다 |

바뀐 파일은 모두 연결된 계약의 `covers`에 포함되어야 합니다. 계약 파일 자체는 예외입니다.
`rein.toml` 같은 정책 파일도 예외이지만, 정책 파일은
[별도의 PR](configuration.md#정책을-바꾸는-방법)로 바꿔야 합니다.

의존성 업데이트처럼 봇이 만든 변경에도 계약이 필요합니다. 이때는 사람이 계약을 적은 빈 커밋을
추가하면 됩니다.

```sh
git commit --allow-empty -m "Accept the update" -m "Rein-Contract: dependencies"
```

## 동작이 바뀌지 않는 작업

문서 수정, 의존성 업데이트, 리팩터링에는 기준을 적지 않아도 됩니다.

```sh
rein contract new dependencies --chore
```

```toml
kind = "chore"
covers = ["Cargo.toml", "Cargo.lock"]
```

대신 `chore` 계약으로는 테스트를 하나라도 줄이거나 건너뛸 수 없습니다. rein은 이 변경이
`chore`라는 사실을 리뷰어에게 알려 줍니다.

## 계약 고치기

이미 병합된 계약은 계약 파일만 담은 PR로 고쳐야 합니다. 그렇지 않으면 코드가 지키지 못한 기준을
같은 PR에서 슬쩍 완화할 수 있습니다. 고친 계약은 누군가 리뷰하고 병합하면 승인된 것으로 봅니다.

에이전트는 계약이 잘못됐다고 생각하더라도 통과하기 위해 계약을 고치면 안 됩니다. 어떤 기준을 왜
충족하지 못했는지 알리고 멈춰야 합니다.

## 예외

테스트를 건너뛰거나 린트 경고를 무시하는 것이 당분간은 맞는 선택일 때도 있습니다. 이럴 때는
사람이 [예외](configuration.md#waiver)를 등록해 허용합니다. 무엇을, 왜, 언제까지 허용하는지
구체적으로 적고, 예외가 필요한 변경보다 먼저 별도의 PR로 병합하세요. 계약이 없는 변경과 실패한
테스트에는 예외를 둘 수 없습니다.
