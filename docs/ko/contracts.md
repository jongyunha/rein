# 계약

계약은 변경한 뒤에 무엇이 참이어야 하는지 적은 것이다. 코드보다 먼저, 또는 코드와
함께 쓰고 저장소에 남긴다. 어느 계약에도 속하지 않는 변경은 rein 이 통과시키지
않는다.

## 쓰기

```sh
rein contract new login-lockout
```

`contracts/login-lockout/` 폴더에 파일 두 개가 생긴다. `spec.md` 에는 무엇이, 누구를
위해, 왜 바뀌는지 자기 말로 적는다. rein 이 읽는 것은 `acceptance.toml` 이다. 글은
한국어로 써도 된다:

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

| 키 | 뜻 | 기본값 |
|---|---|---|
| `kind` | `feature`, 또는 동작을 바꾸지 않는 일이면 `chore` | 꼭 적는다 |
| `status` | `active` 또는 `closed`. 닫힌 계약에는 나중의 변경을 연결할 수 없다 | `active` |
| `covers` | 이 계약으로 고칠 수 있는 파일의 [패턴](configuration.md#패턴) | 꼭 적는다 |
| `criterion` | 참이어야 하는 것. `feature` 에는 하나 이상 있어야 한다 | 없음 |

기준에는 `AC-001` 같은 `id` 와 `text` 가 있다. `kind` 는 사람을 위한 구분이다. 미리
갖춰져 있어야 하는 것은 `requires`, 끝난 뒤에 참인 것은 `ensures`, 언제나 참인 것은
`invariant` 다. `verify` 는 `test` 이고, 사람만 확인할 수 있으면 `manual` 이다.
`manual` 인 기준은 리뷰어에게 나열할 뿐 판정을 막지 않는다.

계약을 게으른 프로그램의 눈으로 본다. 모든 기준을 만족하면서 가장 적게 한다면 무엇을
할까? 그것으로 충분하지 않다면 기준이 빠진 것이다.

## 테스트를 잇는다

`verify = "test"` 인 기준마다 이번 실행에서 돌고 통과한 테스트가 있어야 한다.
테스트는 `<contract>::<criterion>` 모양으로 기준을 가리킨다. 여기서는
`login-lockout::AC-001` 이다:

- 테스트 이름에 넣는다. 대소문자는 가리지 않고 `_` 와 `-` 는 같다. 도구가 모듈까지
  이름에 적는다면 `login_lockout` 모듈의 함수 `ac_001_locks_after_five` 도 맞는다.
- 이름에 넣을 수 없으면 JUnit 파일에서 그 테스트의 속성 `rein-criterion` 에 적는다.
  pytest 에서는 `record_property("rein-criterion", "login-lockout::AC-001")` 이다.
- `rein schema test-results` 형식으로 쓰는 도구라면 `criteria` 필드에 적는다.

`AC-001` 만 적으면 인정하지 않는다. 다른 계약의 테스트가 남은 것일 수 있기 때문이다.

연결된 계약과 아직 열린 기준은 `rein contract status` 가 보여 준다.

## 무엇을 변경으로 보나

rein 은 지금의 상태를 브랜치가 기본 브랜치에서 갈라진 커밋과 견준다. 기본 브랜치는
`origin` 의 것이고, 없으면 로컬의 `main` 이나 `master` 다. 다른 것과 견주려면
`--base <ref>` 로 적는다.

그러니 따로 브랜치를 만들어 일한다. `origin` 없이 `main` 에 바로 커밋하면 견준 것과
다른 데가 없다. 이때 rein 은 판정할 변경이 없다고 말하고 `0` 으로 끝난다.

## 변경을 연결한다

| 상황 | 할 일 |
|---|---|
| 이 변경에서 새로 만든 계약 | 없음. 이미 연결돼 있다 |
| 전에 병합된 계약 | 커밋 메시지의 마지막 문단에 `Rein-Contract: login-lockout` |
| 위와 같지만 아직 커밋하지 않았을 때 | `rein verify fast --contract login-lockout` |

바뀐 파일은 모두 연결된 계약의 `covers` 에 들어 있어야 한다. 계약 파일은 세지 않는다. `rein.toml` 같은
정책 파일도 세지 않는데, 이것은
[따로 PR 을 낸다](configuration.md#누가-고칠-수-있나).

의존성 갱신처럼 봇이 만든 변경에도 계약이 필요하다. 사람이 트레일러를 단 빈 커밋을
더한다:

```sh
git commit --allow-empty -m "Accept the update" -m "Rein-Contract: dependencies"
```

## 동작이 바뀌지 않을 때

문서, 의존성, 리팩터링에는 기준이 필요 없다:

```sh
rein contract new dependencies --chore
```

```toml
kind = "chore"
covers = ["Cargo.toml", "Cargo.lock"]
```

대신 `chore` 로는 테스트의 수를 줄이거나 하나라도 건너뛸 수 없고, rein 이 리뷰어에게
`chore` 였다고 알린다.

## 계약을 고친다

병합된 계약은 계약만 담은 PR 에서 고친다. 그러지 않으면 코드가 지키지 못한 약속을 그
코드와 함께 약하게 만들 수 있다. 누군가 리뷰하고 병합하면 받아들인 것이다.

에이전트는 계약이 틀렸다고 생각해도 통과하려고 고치지 않는다. 어느 기준이 왜 열려
있는지 말하고 멈춘다.

## 예외

테스트를 건너뛰거나 린트 결과를 억제하는 것이 한동안 옳을 때도 있다. 그럴 때 사람이
[예외](configuration.md#waiver)로 허용한다. 무엇을, 왜, 언제까지 허용하는지 정확히
적고, 그것이 필요한 변경보다 먼저 따로 병합한다. 계약이 없는 것과 실패한 테스트에는
예외가 없다.
