# 설정

저장소 맨 위의 `rein.toml` 이 무엇을 검사하고 누가 정하는지 말한다. 다른 설정 파일은
없다. rein 이 모르는 키는 오류다. 잘못 친 글자 때문에 무언가가 조용히 꺼지는 일이
없게 하려는 것이다.

첫 파일은 `rein init` 이 쓴다. 검사를 돌리지 않고 앞뒤가 맞는지만 보려면
`rein check self` 를 쓴다. `rein schema config` 는 편집기에 쓸 JSON 스키마를 출력한다.
이 문서의 예시들은 한 파일을 나눠 놓은 것이다.

## 파일 자체

```toml
rein = "=0.1.0"
lang = "en"
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `rein` | 판정에 쓸 rein 의 버전. CI 는 `=0.1.0` 처럼 정확한 것만 받는다. 자기 컴퓨터에서는 `0.1` 같은 범위도 된다 | 꼭 적는다 |
| `lang` | rein 이 쓰는 언어: `en` 또는 `ko`. `--lang` 과 `REIN_LANG` 이 먼저다 | 시스템의 언어, 모르면 `en` |

## `[[check]]`

rein 이 돌릴 명령이다. `fast` 와 `full` 가운데 쓰는 쪽마다 `when_changed` 없는 검사가
하나는 있어야 한다.

```toml
[[check]]
id = "api:test"
program = "pytest"
args = ["--junitxml={junit_dir}/api.xml"]
cwd = "services/api"
when_changed = ["services/api/**"]
kind = "test"
results = { junit = "{junit_dir}/api.xml" }
exit = { pass = [0, 5], fail = [1], error = [] }
timeout = "5m"

[[check]]
id = "repo:lint"
program = "ruff"
args = ["check", "--output-format=sarif", "--output-file={out_dir}/ruff.sarif"]
profile = ["fast", "full"]
kind = "lint"
results = { sarif = "{out_dir}/ruff.sarif" }
sarif = { rule_prefix = "RUFF", fail_on = ["warning", "error"] }

[[check]]
id = "repo:migrations"
program = "./tools/check-migrations.sh"
profile = ["full"]
rule = "APP-DB-001"
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `id` | `<name>` 또는 `<scope>:<name>`. 소문자로 쓴다 | 꼭 적는다 |
| `program` | 실행할 것. PATH 에 있는 이름이나 `cwd` 에서 본 경로. 셸을 거치지 않으므로 `&&`, `*`, `$X` 는 아무 뜻이 없다 | 꼭 적는다 |
| `args` | 인자를 하나씩 따로 적는다. [자리표시자](#자리표시자) 를 쓸 수 있다 | 없음 |
| `cwd` | 실행할 폴더. 저장소 맨 위에서 본 경로 | 맨 위 |
| `when_changed` | [패턴](#패턴). 맞는 파일이 바뀌지 않았으면 이 검사를 빼고, 뺐다고 말한다 | 언제나 돈다 |
| `profile` | `rein verify fast` 와 `rein verify full` 가운데 어디서 도는지 | 둘 다 |
| `kind` | `test`, `lint`, `build`, `other`. `test` 는 테스트 결과를 꼭 선언한다 | `other` |
| `results.junit` | 이 검사가 쓰는 JUnit XML 파일 | 없음 |
| `results.test_results` | `results.junit` 대신 쓴다. `rein schema test-results` 가 말하는 형식의 파일 | 없음 |
| `results.sarif` | 이 검사가 쓰는 SARIF 2.1.0 파일. `sarif` 도 적어야 한다 | 없음 |
| `sarif.rule_prefix` | 린터의 규칙 이름 앞에 붙는다: `F401` 이 `RUFF-F401` 이 된다 | `results.sarif` 가 있으면 꼭 적는다 |
| `sarif.fail_on` | 막을 수준: `note`, `warning`, `error`. 적은 것 가운데 가장 낮은 것부터 모두 막는다 | `results.sarif` 가 있으면 꼭 적는다 |
| `exit.pass` | 문제가 없다는 뜻의 종료 코드 | `0`. `exit` 를 적으면 꼭 적는다 |
| `exit.fail` | 코드에 문제가 있다는 뜻의 종료 코드. rein 은 `1` 로 끝난다 | 나머지 모두 |
| `exit.error` | 도구가 제대로 돌지 못했다는 뜻의 종료 코드. rein 은 `2` 로 끝난다. `fail` 을 적으면 어디에도 없는 코드는 모두 여기에 든다 | 없음 |
| `rule` | 실패를 보고할 자기 규칙. [`[rules]`](#rules) 를 본다 | rein 의 규칙 |
| `timeout` | `90s`, `10m`, `1h` 처럼 쓴다. 최대 `24h`. 넘으면 rein 은 `3` 으로 끝난다 | `10m` |

`results` 의 경로는 `cwd` 가 있어도 저장소 맨 위에서 본 것이다. 파일을 여럿 쓰는
도구라면 파일 이름에 `*` 를 쓸 수 있다. rein 은 지난 결과를 읽지 않으려고 검사가 돌기
전에 이 파일들을 지운다. git 이 무시하게 해 둔다.

### 자리표시자

| `args` 와 `results` 에 쓰면 | 이것으로 바뀐다 |
|---|---|
| `{out_dir}` | 이번 실행에서 이 검사가 쓸 새 폴더 |
| `{junit_dir}` | 그 안에 있는, JUnit 파일을 둘 폴더 |
| `{changed_files_manifest}` | 바뀐 파일의 경로를 한 줄에 하나씩 적은 파일. `args` 에만 쓴다 |

중괄호 자체를 쓰려면 `{{` 와 `}}` 로 적는다.

### 패턴

저장소 맨 위에서 본 경로다. `*` 와 `?` 는 한 폴더 안에서만 맞고, `**` 는 폴더 몇 개든
맞으며 빗금 사이에 혼자 쓴다: `src/**/*.py`. `**` 나 `*` 가 없으면 파일 하나를
가리킨다. `!`, `{a,b}`, `[ab]` 는 CODEOWNERS 로 옮길 수 없어서 쓰지 못한다.

## `[ownership]`

```toml
[ownership]
human = ["pyproject.toml", "tools/**"]
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `human` | 아래 목록에 더해 사람이 리뷰해야 하는 파일의 [패턴](#패턴) | 없음 |

언제나 사람이 소유하는 것: `rein.toml`, `rules.md`, `CODEOWNERS`, `.rein/baseline/`,
`contracts/`, `TRUST.md`, `.github/`, `.claude/`, `.codex/`, `.cursor/`, 그리고 저장소
안의 파일인 `program`. 누가 고쳤는지는 rein 이 알 수 없다. 이 파일들의 주인이
CODEOWNERS 에 있는지 확인하고, 바뀐 것을 리뷰어에게 나열한다. 리뷰를 꼭 받게 하는 것은
[서버](github.md) 의 일이다.

테스트 도구와 린터의 설정, `args` 에만 나오는 스크립트를 여기에 더한다.

## `[enforce]`

```toml
[enforce]
server = true
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `server` | 판정과 주인의 리뷰가 없으면 서버가 병합을 거절하는지. 사람이 적고, rein 은 그대로 믿는다 | `true` |

둘 다 사실이 될 때까지는 `false` 로 적는다. 그러면 판정할 때마다 그렇다고 알리고,
CODEOWNERS 는 확인하지 않는다.

## `[markers]`

결과 파일이 말해 주지 않는 것을 소스에서 찾는다: 테스트가 정말 무언가를 단언하는지,
소스에서 꺼 둔 테스트가 있는지. 이 부분이 없으면 rein 은 찾지 않고, 찾지 않았다고
말한다.

```toml
[markers]
test_files = ["services/api/tests/**/*.py"]
assertion = ['^\s*assert\b', '\bpytest\.raises\(']
skip = ['\bpytest\.mark\.(skip|skipif|xfail)\b', '\bpytest\.skip\(']
comment = ["#"]
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `test_files` | 테스트가 든 파일의 [패턴](#패턴). 맞는 파일이 없으면 rein 은 `3` 으로 끝난다 | 꼭 적는다 |
| `assertion` | 무언가를 단언하는 줄의 정규식. 기준을 가리키는 테스트에는 이런 줄이 있어야 한다 | 없음 |
| `skip` | 테스트를 끄는 줄의 정규식. 새로 생기면 막는다 | 없음 |
| `comment` | `//` 처럼 주석을 시작하는 것, 또는 `/*…*/` 처럼 양 끝 사이에 `…` 를 적은 것. 주석 안은 찾지 않는다 | 없음 |

`assertion` 과 `skip` 가운데 하나는 있어야 한다. 작은따옴표로 적으면 역슬래시가 그대로
남는다.

## `[rules]`

```toml
[rules]
prefix = "APP"
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `prefix` | 자기 규칙의 ID 가 시작하는 말. 대문자와 숫자 2~10자이고 `CORE` 는 쓸 수 없다 | `[rules]` 가 있으면 꼭 적는다 |

이 부분이 있으면 rein 은 저장소 맨 위의 `rules.md` 를 읽는다. 규칙마다 왜 있는지, 어기면
어떻게 고치는지, 어떤 검사가 찾는지 적는다. 글은 한국어로 써도 된다:

```markdown
## APP-DB-001 Every migration can be undone

- check: repo:migrations
- why: a failed release has to be rolled back
- fix: add a down script
```

사람이 지켜보는 규칙이면 `check: review-only` 라고 적는다. `rein rules` 는 모든 규칙을
나열하고 `rein rules APP-DB-001` 은 하나를 설명한다.

## `[redact]`

```toml
[redact]
env = ["DATABASE_URL"]
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `env` | 값을 화면과 기록에서 가릴 환경 변수. 4자가 안 되는 값은 가리지 않는다 | 없음 |

GitHub 토큰처럼 흔한 토큰과 개인 키는 언제나 가린다. 이것은 안전망일 뿐이다. 코드에
든 비밀값을 찾으려면 그런 도구를 검사로 선언한다.

## `[[waiver]]`

예외 하나를 정한 날까지 허용한다.

```toml
[[waiver]]
rule = "CORE-TEST-003"
check = "api:test"
tests = ['tests.test_mail :: test_sends_a_mail']
reason = "The mail server for tests is being replaced"
expires = "2027-01-31"
approved_by = "@you"
```

| 키 | 뜻 | 기본값 |
|---|---|---|
| `rule` | `CORE-TEST-002`(테스트가 사라짐), `CORE-TEST-003`(건너뜀), `CORE-ESC-001`(린트 결과를 억제함), `CORE-ESC-002`(소스에서 끔) | 꼭 적는다 |
| `check` | 어느 검사의 것인지 | 꼭 적는다. `CORE-ESC-002` 에는 적을 수 없다 |
| `tests` | rein 이 출력한 그대로 적은 테스트. `CORE-TEST` 로 시작하는 두 규칙에 쓴다 | 그 규칙이면 꼭 적는다 |
| `escapes` | 위와 같다. `CORE-ESC` 로 시작하는 두 규칙에 쓴다 | 그 규칙이면 꼭 적는다 |
| `reason` | 이유 | 꼭 적는다 |
| `expires` | 마지막 날(UTC) | 꼭 적는다 |
| `approved_by` | 정한 사람 | 꼭 적는다 |

예외는 병합된 뒤에야 효력이 있다. 그래서 자기가 하던 변경을 스스로 봐줄 수 없다.
마지막 날이 지나면 누군가 지울 때까지 모든 변경을 막는다. 판정할 때마다 모든 예외와
그 날짜가 나온다.

## 누가 고칠 수 있나

`rein.toml`, `rules.md`, CODEOWNERS, `.rein/baseline/` 의 기준선이 정책이다. 변경은
자기가 들고 온 정책이 아니라 들어갈 브랜치의 정책으로 판정한다. 정책과 다른 것을 함께
고친 PR 은 막는다.

예외가 둘 있고, 둘 다 사람이 봐야 한다:

- 정책만 고친 PR 에는 계약이 필요 없다. rein 은 새 정책의 앞뒤가 맞는지만 보고
  검사는 하나도 돌리지 않는다. 이때의 `0` 은 코드에 대해 아무것도 말하지 않는다.
- `rein.toml` 을 처음 들여오는 변경은 바로 그 `rein.toml` 로, 계약 없이 판정한다.

새 테스트를 병합한 뒤에는 이런 PR 로 기준선을 갱신한다. 그러지 않으면 그 테스트가
사라져도 아무도 모른다:

```sh
rein escapes --update-baseline
```
