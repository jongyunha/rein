# 설정

저장소 최상위 폴더의 `rein.toml`에서 무엇을 검사하고 누가 결정하는지 정합니다. 다른 설정 파일은
없습니다. rein이 모르는 키가 있으면 오류로 처리합니다. 오타 때문에 검사가 조용히 꺼지는 일을
막기 위해서입니다.

처음에는 `rein init`으로 파일을 만드세요. 검사는 실행하지 않고 설정에 문제가 없는지만 보려면
`rein check self`를 사용합니다. 편집기에 연결할 JSON 스키마는 `rein schema config`로 출력할 수
있습니다. 이 문서의 예시는 하나의 파일을 부분별로 나눈 것입니다.

## 기본 설정

```toml
rein = "=0.1.2"
lang = "en"
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `rein` | 판정에 사용할 rein 버전. CI에서는 `=0.1.2`처럼 정확한 버전만 쓸 수 있고, 내 컴퓨터에서는 `0.1` 같은 범위도 됩니다 | 필수 |
| `lang` | rein이 사용할 언어: `en` 또는 `ko`. `--lang`과 `REIN_LANG`이 우선합니다 | 시스템 언어. 알 수 없으면 `en` |

## `[[check]]`

rein이 실행할 명령입니다. `fast`와 `full` 중 사용하는 프로필마다 `when_changed`가 없는 검사가
하나 이상 있어야 합니다.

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

| 키 | 의미 | 기본값 |
|---|---|---|
| `id` | `<name>` 또는 `<scope>:<name>` 형식의 소문자 이름 | 필수 |
| `program` | 실행할 프로그램. PATH에 있는 이름이나 `cwd` 기준의 경로를 적습니다. 셸을 거치지 않으므로 `&&`, `*`, `$X`는 동작하지 않습니다 | 필수 |
| `args` | 인자 목록. 하나씩 나눠 적으며 [자리표시자](#자리표시자)를 쓸 수 있습니다 | 없음 |
| `cwd` | 명령을 실행할 폴더. 저장소 최상위 폴더 기준의 경로입니다 | 저장소 최상위 폴더 |
| `when_changed` | [패턴](#패턴)에 맞는 파일이 바뀌지 않았으면 검사를 건너뛰고, 건너뛰었다고 알려 줍니다 | 항상 실행 |
| `profile` | 검사를 실행할 프로필. `rein verify fast`의 `fast`, `rein verify full`의 `full` | 둘 다 |
| `kind` | `test`, `lint`, `build`, `other` 중 하나. `test`이면 테스트 결과 파일을 반드시 지정해야 합니다 | `other` |
| `results.junit` | 검사가 만드는 JUnit XML 파일 | 없음 |
| `results.test_results` | `results.junit` 대신 사용하는 결과 파일. 형식은 `rein schema test-results`로 볼 수 있습니다 | 없음 |
| `results.sarif` | 검사가 만드는 SARIF 2.1.0 파일. `sarif`도 함께 설정해야 합니다 | 없음 |
| `sarif.rule_prefix` | 린터의 규칙 이름 앞에 붙일 말. `RUFF`로 정하면 `F401`이 `RUFF-F401`이 됩니다 | `results.sarif`가 있으면 필수 |
| `sarif.fail_on` | 막을 심각도: `note`, `warning`, `error`. 적은 것 중 가장 낮은 심각도부터 그 이상을 모두 막습니다 | `results.sarif`가 있으면 필수 |
| `exit.pass` | 문제가 없음을 뜻하는 종료 코드 | `0`. `exit`를 적으면 필수 |
| `exit.fail` | 코드에 문제가 있음을 뜻하는 종료 코드. rein은 `1`로 끝납니다 | 나머지 코드 전부 |
| `exit.error` | 도구가 제대로 실행되지 않았음을 뜻하는 종료 코드. rein은 `2`로 끝납니다. `fail`을 지정하면 어디에도 적지 않은 코드는 모두 여기에 해당합니다 | 없음 |
| `exit.undecided` | 필요한 서버가 응답하지 않을 때처럼, 검사가 판정하지 못했음을 뜻하는 종료 코드. 다른 검사가 문제를 찾았더라도 rein은 `3`으로 끝납니다 | 없음 |
| `rule` | 검사가 실패했을 때 표시할 저장소 규칙. [`[rules]`](#rules)를 참고하세요 | rein의 기본 규칙 |
| `timeout` | 제한 시간. `90s`, `10m`, `1h`처럼 적고 최대 `24h`까지 가능합니다. 시간을 넘기면 rein은 `3`으로 끝납니다 | `10m` |

`results`의 경로는 `cwd`를 지정해도 항상 저장소 최상위 폴더를 기준으로 합니다. 결과 파일을 여러 개
만드는 도구라면 파일 이름에 `*`를 쓸 수 있습니다. rein은 이전 결과를 잘못 읽지 않도록 검사를
실행하기 전에 이 파일들을 지웁니다. 결과 파일은 git이 무시하도록 설정하세요.

모듈마다 결과 폴더가 따로 있다면 폴더 자리에도 [패턴](#패턴)을 쓸 수 있습니다. rein은 일치하는
폴더의 결과를 모두 읽습니다.

```toml
results = { junit = "**/build/test-results/test/*.xml" }
```

이렇게 폴더를 패턴으로 적었을 때, 일치하는 파일 중 하나라도 git이 추적하거나 테스트 결과가 아니면
rein은 아무것도 지우지 않고 `2`로 끝납니다. 링크, `.git`, `.rein`, 다른 git 저장소 안은 찾아보지
않습니다. 모듈 하나만 결과를 만들지 않으면 나머지 모듈의 결과로 판정합니다. 이때 빠진 테스트는
기준선과 비교할 때 드러납니다.

### 릴리스하기 전에

base 브랜치에서는 base와 다른 것이 없으므로 `when_changed`가 있는 검사를 모두 건너뜁니다. 아래 명령은
모든 검사를 실행합니다.

```sh
rein verify full --all
```

지금 있는 커밋 전체를 그 커밋의 정책과 기준선으로 판정합니다. 계약을 묻지 않으므로, 아직 병합되지
않은 커밋이거나 고친 파일이 있으면 rein은 `2`로 끝납니다. 기본 브랜치가 아닌 곳에 병합했다면
`--base`로 그 브랜치를 지정하세요.

### 자리표시자

| `args`와 `results`에 쓰는 표시 | 바뀌는 값 |
|---|---|
| `{out_dir}` | 이번 실행에서 이 검사가 사용할 새 폴더 |
| `{junit_dir}` | 위 폴더 안에 있는 JUnit 파일용 폴더 |
| `{changed_files_manifest}` | 바뀐 파일의 경로를 한 줄에 하나씩 적은 파일. `args`에서만 쓸 수 있습니다 |
| `{merge_base}` | 이번 변경과 비교하는 커밋의 전체 ID. `args`에서만 쓸 수 있습니다 |

변경을 base와 직접 비교하는 검사라면 커밋을 따로 찾지 말고 `{merge_base}`를 받아 쓰세요. 그래야
rein과 다른 커밋을 기준으로 삼는 일이 없습니다. 예를 들어 아래 명령은 추가, 수정, 삭제된 파일과
어떤 파일의 바뀌기 전 내용을 보여 줍니다.

```sh
git diff --name-status "$1"
git show "$1:db/schema.sql"
```

바뀐 파일에 관련된 테스트만 실행하는 검사는 `{changed_files_manifest}`를 써야 합니다. `{merge_base}`만
쓰면 rein은 테스트가 모두 실행된다고 보고, 실행되지 않은 테스트를 사라진 것으로 보고합니다.

중괄호를 글자 그대로 쓰려면 `{{`와 `}}`로 적으세요.

### 패턴

저장소 최상위 폴더 기준의 경로를 적습니다. `*`와 `?`는 한 폴더 안에서만 일치합니다. `**`는 폴더
깊이와 관계없이 일치하며, `src/**/*.py`처럼 빗금 사이에 단독으로 써야 합니다. `*`나 `**`가 없으면
파일 하나를 가리킵니다. `!`, `{a,b}`, `[ab]`는 CODEOWNERS에서 표현할 수 없으므로 지원하지 않습니다.

## `[ownership]`

```toml
[ownership]
human = ["pyproject.toml", "tools/**"]
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `human` | 아래 기본 목록 외에 사람이 리뷰해야 하는 파일의 [패턴](#패턴) | 없음 |

다음 파일은 항상 사람이 리뷰해야 합니다: `rein.toml`, `rules.md`, `CODEOWNERS`, `.rein/baseline/`,
`contracts/`, `TRUST.md`, `.github/`, `.claude/`, `.codex/`, `.cursor/`, 그리고 저장소 안의 파일을
가리키는 `program`. rein은 누가 파일을 고쳤는지 알 수 없습니다. 대신 이 파일들의 소유자가
CODEOWNERS에 지정되어 있는지 확인하고, 바뀐 파일을 리뷰어에게 보여 줍니다. 리뷰를 실제로 강제하는
것은 [서버](github.md)의 역할입니다.

테스트 도구와 린터의 설정 파일, `args`에만 나오는 스크립트는 `human`에 직접 추가하세요.

## `[enforce]`

```toml
[enforce]
server = true
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `server` | 판정이나 소유자의 리뷰가 없을 때 서버가 병합을 막는지 여부. 사람이 직접 적으며, rein은 사실인지 확인하지 않습니다 | `true` |

판정과 리뷰가 모두 필수로 설정될 때까지는 `false`로 두세요. `false`이면 판정할 때마다 그 사실을
알려 주고, CODEOWNERS는 확인하지 않습니다.

## `[markers]`

결과 파일만으로는 알 수 없는 것을 소스에서 찾습니다. 테스트가 실제로 무언가를 검증하는지, 소스에서
꺼 둔 테스트가 있는지 확인할 수 있습니다. 이 항목이 없으면 rein은 확인하지 않았다고 알려 줍니다.

```toml
[[markers]]
test_files = ["services/api/tests/**/*.py"]
assertion = ['^\s*assert\b', '\bpytest\.raises\(']
skip = ['\bpytest\.mark\.(skip|skipif|xfail)\b', '\bpytest\.skip\(']
comment = ["#"]
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `test_files` | 테스트가 들어 있는 파일의 [패턴](#패턴). 일치하는 파일이 없으면 rein은 `3`으로 끝납니다 | 필수 |
| `assertion` | 값을 검증하는 줄을 찾는 정규식. 계약의 기준에 연결된 테스트에는 이런 줄이 있어야 합니다 | 없음 |
| `skip` | 테스트를 끄는 줄을 찾는 정규식. 새로 추가되면 막습니다 | 없음 |
| `comment` | 주석 기호. `//`처럼 시작 기호를 적거나, `/*…*/`처럼 시작과 끝 사이에 `…`를 넣어 적습니다. 주석 안은 검사하지 않습니다 | 없음 |

`assertion`과 `skip` 중 하나는 반드시 있어야 합니다. 정규식을 작은따옴표로 감싸면 역슬래시를 그대로
쓸 수 있습니다.

패턴이 어떤 줄을 찾는지 확인하려면 다음 명령을 실행하세요. 찾은 줄을 패턴별로 보여 주고, 아무것도
찾지 못한 패턴도 알려 줍니다. 이때 작업 폴더에 있는 `rein.toml`을 그대로 사용합니다.

```sh
rein escapes --markers
```

패턴이 한 묶음이면 `[markers]`를 쓸 수 있습니다. 여러 묶음이면 위 Python 예시와
아래 Kotlin, TypeScript 예시처럼 모두 `[[markers]]`로 적으세요. 이렇게 하면
웹 테스트에서만 `expect(...)`를 단언으로 셉니다.

```toml
[[markers]]
test_files = ["api/src/test/**/*.kt"]
assertion = ['\bshouldBe\b', '\bassertEquals\(']
skip = ['@Disabled\b']
comment = ["//", "/*…*/"]

[[markers]]
test_files = ["web/src/**/*.test.ts", "web/src/**/*.test.tsx"]
assertion = ['\bexpect\s*\(']
skip = ['\b(it|test|describe)\.skip\b']
comment = ["//", "/*…*/"]
```

어느 한 묶음이라도 파일을 찾지 못하면 `rein verify`는 `3`으로 끝납니다.
한 파일이 여러 묶음에 속하면 각 묶음의 주석 문법과 표지 패턴을 따로 적용합니다.
`assertion`이 없는 묶음에서는 빈 테스트를 확인하지 않습니다. 같은 줄의 건너뜀은
여러 묶음에서 찾아도 한 번만 셉니다.

묶음이 여럿이면 `rein escapes --markers`는 선언 순서대로 1부터 번호를 붙입니다.
JSON에서는 각 패턴의 `group`에 이 번호가 나옵니다.

## `[rules]`

```toml
[rules]
prefix = "APP"
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `prefix` | 저장소 규칙의 ID 앞에 붙일 말. 대문자와 숫자로 2~10자이며 `CORE`는 쓸 수 없습니다 | `[rules]`가 있으면 필수 |

이 항목이 있으면 rein은 저장소 최상위 폴더의 `rules.md`를 읽습니다. 규칙마다 필요한 이유, 어겼을 때
고치는 방법, 위반을 찾아내는 검사를 적습니다. 내용은 한국어로 써도 됩니다.

```markdown
## APP-DB-001 Every migration can be undone

- check: repo:migrations
- why: a failed release has to be rolled back
- fix: add a down script
```

검사 없이 사람이 직접 확인하는 규칙에는 `check: review-only`라고 적으세요. `rein rules`는 모든 규칙을
보여 주고, `rein rules APP-DB-001`은 해당 규칙을 자세히 설명합니다.

## `[redact]`

```toml
[redact]
env = ["DATABASE_URL"]
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `env` | 화면과 기록에서 값을 가릴 환경 변수. 4자보다 짧은 값은 가리지 않습니다 | 없음 |

GitHub 토큰처럼 널리 쓰이는 토큰과 개인 키는 항상 가립니다.

검사가 실패했는데 결과 파일에 이유가 없으면, 판정과 `summary.json`에 그 검사의 `stderr.log`와
`stdout.log` 마지막 20줄이 나옵니다. 검사가 출력할 수 있는 비밀값은 여기에 적어 두세요.

다만 이 기능은 안전망일 뿐입니다.
코드에 들어간 비밀값을 찾으려면 전용 도구를 검사로 추가하세요.

## `[[waiver]]`

특정한 예외 하나를 정해진 날짜까지 허용합니다.

```toml
[[waiver]]
rule = "CORE-TEST-003"
check = "api:test"
tests = ['tests.test_mail :: test_sends_a_mail']
reason = "The mail server for tests is being replaced"
expires = "2027-01-31"
approved_by = "@you"
```

| 키 | 의미 | 기본값 |
|---|---|---|
| `rule` | 예외를 둘 규칙: `CORE-TEST-002`(테스트가 사라짐), `CORE-TEST-003`(테스트를 건너뜀), `CORE-ESC-001`(린트 경고를 무시함), `CORE-ESC-002`(소스에서 테스트를 끔) | 필수 |
| `check` | 예외를 둘 검사 | 필수. `CORE-ESC-002`에는 쓸 수 없습니다 |
| `tests` | 예외로 둘 테스트. rein이 출력한 이름을 그대로 적습니다 | `CORE-TEST`로 시작하는 규칙이면 필수 |
| `escapes` | 예외로 둘 항목. rein이 출력한 ID를 그대로 적습니다 | `CORE-ESC`로 시작하는 규칙이면 필수 |
| `reason` | 예외가 필요한 이유 | 필수 |
| `expires` | 예외가 유효한 마지막 날(UTC) | 필수 |
| `approved_by` | 예외를 승인한 사람 | 필수 |

예외는 병합된 뒤에만 효력이 있습니다. 따라서 작업 중인 변경에서 스스로 예외를 만들어 통과할 수
없습니다. 마지막 날이 지난 예외가 남아 있으면 누군가 지울 때까지 모든 변경을 막습니다. 등록된
예외와 만료일은 판정할 때마다 표시됩니다.

## 정책을 바꾸는 방법

`rein.toml`, `rules.md`, CODEOWNERS와 `.rein/baseline/`의 기준선을 정책이라고 합니다. rein은 변경에
포함된 정책이 아니라, 병합될 브랜치에 있는 정책으로 변경을 판정합니다. 정책과 다른 파일을 함께
고친 PR은 막습니다.

다음 두 경우는 예외이며, 모두 사람이 확인해야 합니다.

- 정책만 고친 PR에는 계약이 필요하지 않습니다. rein은 새 정책에 모순이 없는지만 확인하고 검사는
  실행하지 않습니다. 따라서 이때의 `0`은 코드가 올바르다는 뜻이 아닙니다.
- `rein.toml`을 처음 추가하는 변경은 추가한 `rein.toml`로 판정하며, 계약이 없어도 됩니다.

새 테스트를 병합한 뒤에는 기준선을 갱신하는 PR도 올리세요. 기준선에 없는 테스트는 나중에 사라져도
알아챌 수 없습니다.

```sh
rein escapes --update-baseline
```

`rein.toml`을 처음 추가할 때는 PR을 따로 올리지 않아도 됩니다. 그 브랜치에서 위 명령을 실행하고,
`.rein/baseline/`을 `rein.toml`과 함께 커밋하세요.
