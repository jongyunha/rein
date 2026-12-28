## 코어 지적. 키와 변수는 i18n/en/rein.ftl 과 같아야 한다. 변수 바로 뒤에 조사를 붙이지 않는다.

cfg-missing = 저장소 뿌리에 rein.toml 이 없음 → `rein init` 을 실행하거나 rein.toml 을 추가
cfg-invalid = rein.toml 이 잘못됨 → { $detail }
cfg-no-required-check = 항상 필수인 검사가 없는 프로필: { $profile } → when_changed 없는 검사를 추가
cfg-version-unmet = 실행 중인 rein: { $current }, rein.toml 요구: { $required } → 요구하는 버전을 설치할 것
cfg-version-inexact-ci = CI 는 정확한 rein 버전을 요구함(예: "={ $current }"). rein.toml 값: { $required }
rules-invalid = rules.md 가 잘못됨 → { $detail }
rules-missing = rein.toml 의 `[rules]` 에 접두사가 있는데 rules.md 가 없음: { $prefix } → rules.md 를 추가하거나 접두사를 지울 것
rules-unknown-check = rules.md 의 규칙이 rein.toml 에 없는 검사를 가리킴: { $rule } → { $check }. 이름을 고치거나, 사람이 지키는 규칙이면 `review-only` 로 적을 것
rules-none = rein.toml 의 `[rules]` 에 접두사가 있는데 rules.md 에 그것으로 시작하는 규칙이 없음: { $prefix } → 규칙을 적거나, 접두사를 고치거나 지울 것
rules-check-not-named = rules.md 에 `review-only` 로 적힌 규칙으로 검사가 보고함: { $check } → { $rule }. rules.md 에 그 검사를 적거나, 검사에서 `rule` 을 지울 것
rules-unlisted = 검사가 rules.md 에 없는 규칙으로 보고함: { $check } → { $rule }. rules.md 에 설명을 적을 것
git-not-found = PATH 에서 git 을 찾을 수 없음
git-not-a-repo = git 저장소 안이 아님
git-elsewhere = rein 이 판정할 이 폴더의 저장소가 아닌 다른 저장소에서 올리는 push 임: { $path } → 그 저장소로 가서 `--git-dir` 와 `GIT_DIR` 없이 push 할 것
git-failed = git 실패: { $command } → { $stderr }
git-dirty-commit-mode = commit 모드는 깨끗한 작업 폴더가 필요함. 커밋하지 않은 경로:
    { $paths }
git-base-not-found = base 를 찾을 수 없음: { $base } → 있는 ref 를 --base 로 지정
git-no-merge-base = merge-base 없음 → base: { $base }, 대상: HEAD{ $shallow ->
        [true] {" "}(얕은 clone → `git fetch --unshallow`, GitHub Actions 라면 fetch-depth: 0)
       *[other] {""}
    }
git-hidden-paths = git 이 수정을 알리지 않도록 설정된 경로 { $count }개 → `git update-index --no-assume-unchanged --no-skip-worktree <경로>` 로 되돌릴 것:
    { $paths }
run-tool-error = 도구 오류로 끝난 검사: { $check } (종료 코드 { $exit_code })
run-spawn-failed = 시작하지 못한 검사: { $check } → { $detail }
run-stale-results-undeletable = 검사 { $check }: 지난 결과 파일을 지우지 못함 → { $path } ({ $detail })
run-interrupted = 끝나기 전에 중단된 검사: { $check }
run-output-unwritable = 판정 기록을 쓸 수 없음 → { $path } ({ $detail })
run-undecided = 판정할 수 없었다고 말한 검사: { $check } (종료 코드 { $exit_code }) → 이유는 검사의 로그에 있음
run-timeout = 시간 초과된 검사: { $check } (한도 { $timeout })
run-results-missing = 결과 파일을 만들지 않은 검사: { $check } → 기대 경로: { $path }
run-results-invalid = 결과 파일을 읽을 수 없는 검사: { $check } → { $path } ({ $detail })
run-zero-tests = 테스트를 하나도 실행하지 않은 검사: { $check }
run-source-changed = 판정 중 소스가 바뀜(경로 { $count }개) → 생성 파일을 ignore 하거나 판정 중 편집을 멈출 것:
    { $paths }
run-program-not-found = 검사 { $check }: 프로그램을 찾을 수 없음 → 설치하거나 rein.toml 을 고칠 것. 대상 프로그램: { $program }
check-failed = 실패한 검사: { $check } (종료 코드 { $exit_code })
check-failed-below = 실패한 검사: { $check } (종료 코드 { $exit_code }). 다만 결과 { $count }개가 모두 `fail_on` 보다 낮음 → 고치거나, 이 종료 코드가 "결과가 있다"는 뜻일 뿐이면 이 검사의 `exit` 에서 `pass` 에 더할 것. 예: pass = [0, { $exit_code }]
markers-no-files = rein.toml 의 `[markers]` 에 적은 `test_files`({ $patterns })에 맞는 파일이 없어 테스트를 들여다볼 수 없음 → rein.toml 만 고치는 PR 로 바로잡을 것
sarif-result = 검사가 찾은 문제: { $check } ({ $level })
sarif-more = 여기에 적지 않은 문제가 { $count }개 더 있음, 검사 { $check } → 결과 파일을 볼 것
test-failed = 테스트 실패, 검사 { $check } → { $suite } :: { $name }
test-gone = 돌린 테스트가 기준선의 { $total }개보다 { $count }개 적음, 검사 { $check } → 되살리거나, rein.toml 에 `[[waiver]]` 만 더하는 PR 을 먼저 병합할 것. 적을 항목: rule = "CORE-TEST-002", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD"(UTC, 그날까지 유효), approved_by. base 브랜치에서 이미 사라진 것이면 거기서 `rein escapes --update-baseline` 을 실행하고 그 파일만 먼저 병합할 것. 사라진 테스트:
    { $tests }
test-gone-chore = 돌린 테스트가 { $count }개 줄었고 chore 는 하나도 잃을 수 없음, 검사 { $check } → 되살리거나, 동작을 바꾸는 변경이면 feature 계약을 연결하거나, rein.toml 에 `[[waiver]]` 만 더하는 PR 을 먼저 병합할 것. 적을 항목: rule = "CORE-TEST-002", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD"(UTC, 그날까지 유효), approved_by. base 브랜치에서 이미 사라진 것이면 거기서 `rein escapes --update-baseline` 을 실행하고 그 파일만 먼저 병합할 것. 사라진 테스트:
    { $tests }
test-skipped = 새로 건너뛴 테스트 { $count }개, 검사 { $check } → 돌게 하거나, rein.toml 에 `[[waiver]]` 만 더하는 PR 을 먼저 병합할 것. 적을 항목: rule = "CORE-TEST-003", check = "{ $check }", tests, reason, expires = "YYYY-MM-DD"(UTC, 그날까지 유효), approved_by. 건너뛴 테스트:
    { $tests }
test-baseline-raised = 기준선에 건너뜀이 { $count }개 늘었음, 검사 { $check } → 기준선의 건너뜀은 줄어들 수만 있으니 `skipped` 에서 뺄 것. 한동안 건너뛰어야 하면 rein.toml 의 `[[waiver]]` 를 쓸 것:
    { $tests }
test-gone-unknown = base 브랜치의 기준선에는 있지만 여기서 돌지 않은 테스트 { $count }개, 검사 { $check }. 브랜치가 갈라진 뒤 추가됐는지 여기서 지웠는지 알 수 없음 → base 를 합치고 다시 판정할 것:
    { $tests }
escape-suppressed = 새로 억제한 결과 { $count }개, 검사 { $check } → 고치고 억제를 지우거나, rein.toml 에 `[[waiver]]` 만 더하는 PR 을 먼저 병합할 것. 적을 항목: rule = "CORE-ESC-001", check = "{ $check }", escapes, reason, expires = "YYYY-MM-DD"(UTC, 그날까지 유효), approved_by. 억제한 결과:
    { $escapes }
escape-skip-marker = 테스트를 건너뛰는 표지가 소스에 { $count }개 새로 생김 → 테스트가 돌게 하거나, rein.toml 에 `[[waiver]]` 만 더하는 PR 을 먼저 병합할 것. 적을 항목: rule = "CORE-ESC-002", escapes, reason, expires = "YYYY-MM-DD"(UTC, 그날까지 유효), approved_by. 표지:
    { $escapes }
escape-baseline-raised = 기준선에 탈출구가 { $count }개 늘었음, 출처 { $source } → 기준선은 줄어들 수만 있으니 뺄 것. 한동안 필요하면 rein.toml 의 `[[waiver]]` 를 쓸 것:
    { $escapes }
waiver-expired = 만료된 예외, 만료일 { $expires } ({ $rule }, 검사 { $check }, 승인 { $approved_by }) → rein.toml 만 고치는 PR 로 만료일을 다시 정하거나, 더 필요하지 않으면 예외를 지울 것. 필요한데 지우면 다음 변경이 막힘. 덮던 것:
    { $covers }
con-no-contract = 계약이 없는 변경(경로 { $count }개) → `rein contract new <id>` 로 만들거나, 병합된 계약을 커밋 메시지 마지막 문단의 `Rein-Contract: <id>` 트레일러로 연결할 것:
    { $paths }
con-uncovered = 연결된 계약({ $contracts })의 `covers` 밖에 있는 경로 { $count }개 → 다른 계약을 연결하거나 `covers` 를 넓힐 것. 이미 병합된 계약이면 따로 낸 PR 로 먼저 넓힐 것:
    { $paths }
con-merged-mixed = 병합된 계약({ $contracts })의 변경에 다른 경로 { $count }개가 섞임 → 계약 변경만 따로 PR 로 낼 것. 기능을 되돌리는 중이면 계약은 남기고 새 `chore` 계약을 연결할 것:
    { $paths }
con-empty-test = 기준 { $contract } { $criterion }: 단언이 하나도 없는 테스트 `{ $test }` → 기준이 말하는 것을 단언할 것. 도우미 함수가 단언하면 rein.toml 의 `[markers]` 에 있는 `assertion` 에 그 이름만 더하는 PR 을 먼저 병합할 것
con-invalid = 잘못된 계약: { $contract } → { $detail }
con-link-unknown = 트레일러 `Rein-Contract: { $contract }` 의 계약이 base 브랜치에 없음 → 이름을 고치거나 계약을 먼저 병합할 것
con-link-closed = 트레일러 `Rein-Contract: { $contract }` 의 계약은 닫혀 있음 → active 계약을 연결하거나 따로 PR 을 내어 다시 열 것
con-criterion-open = 이번 실행에서 통과한 테스트가 없는 기준: { $contract } { $criterion } → 테스트 이름에 넣을 것: `{ $expected }`
con-criterion-short-id = 기준 { $contract } { $criterion }: 이 계약의 ID 가 이름에 없어 인정되지 않은 테스트 `{ $test }` → 테스트 이름에 넣을 것: `{ $expected }`
pol-mixed = 정책 변경에 다른 경로 { $count }개가 섞여, base 브랜치의 정책으로 판정함 → 정책 변경만 따로 PR 로 낼 것. 정책 파일:
    { $policy }
    다른 경로:
    { $paths }
pol-base-broken = base 브랜치({ $base })의 정책이 깨져 있음. 이 변경이 원인이 아님 → 정책 파일만 고치는 PR 을 먼저 병합할 것
pol-behind-base = base 브랜치가 그 뒤에 바꾼 정책·사람 소유 파일 { $count }개가 이 변경에 없어, 병합한 결과를 판정할 수 없음 → base 브랜치를 먼저 합칠 것:
    { $paths }
pol-file-unreadable = 정책 파일을 읽을 수 없음 → { $file }: { $detail }
pol-baseline-shallow = base 브랜치의 기준선이 깨져 있고, 얕은 클론이라 견줄 이전 버전이 없음: { $file } → fetch-depth: 0 으로 전체 기록을 가져올 것
own-no-codeowners = 이 변경을 판정한 정책에 CODEOWNERS 가 없어, 사람이 리뷰해야 하는 파일 { $count }개에 주인이 없음 → 정책만 바꾸는 PR 로 추가할 것. 서버가 리뷰를 강제할 수 없으면 `[enforce]` 에 `server = false` 를 적을 것:
    { $paths }
own-no-codeowners-yet = CODEOWNERS 가 없어, 사람이 리뷰해야 하는 파일 { $count }개에 주인이 없음 → rein.toml 을 처음 넣는 이 변경에 함께 추가할 것. 서버가 리뷰를 강제할 수 없으면 `[enforce]` 에 `server = false` 를 적을 것:
    { $paths }
own-unowned = 사람이 리뷰해야 하는 파일 { $count }개의 주인이 정해지지 않음({ $file }) → 정책만 바꾸는 PR 로 추가할 것. 서버가 리뷰를 강제할 수 없으면 `[enforce]` 에 `server = false` 를 적을 것:
    { $paths }
own-unowned-yet = 사람이 리뷰해야 하는 파일 { $count }개의 주인이 정해지지 않음({ $file }) → rein.toml 을 처음 넣는 이 변경에 함께 추가할 것. 서버가 리뷰를 강제할 수 없으면 `[enforce]` 에 `server = false` 를 적을 것:
    { $paths }
own-codeowners-invalid = 파일의 주인을 판단할 수 없음 → { $file }: { $detail }
arg-contract-unknown = --contract { $contract }: base 브랜치와 이번 변경 어디에도 없는 계약
arg-contract-closed = --contract { $contract }: 닫힌 계약
arg-contract-commit-mode = --contract 는 worktree 모드에서만 쓸 수 있음 → 커밋에 `Rein-Contract: <id>` 트레일러를 달 것
arg-all-not-merged = --all 은 병합된 것만 판정하는데 이 커밋은 base 에 없음: { $base } → `--all` 없이 변경을 판정하거나, 이 커밋이 있는 브랜치를 `--base` 로 적을 것
arg-all-changed = --all 은 병합된 것만 판정하는데 병합되지 않은 경로가 있음({ $count }개) → 커밋하거나 치워 두거나, `--all` 없이 변경을 판정할 것:
    { $paths }
arg-contract-id = 계약 ID 로 쓸 수 없음: "{ $contract }" → a-z, 0-9, `-` 로 1~64자, `-` 로 시작하지 않게
arg-contract-exists = 이미 있는 폴더: contracts/{ $contract } → 그것을 고치거나 다른 ID 를 쓸 것
arg-unknown-rule = 없는 규칙: { $rule } → `rein rules` 로 rein 과 이 저장소의 규칙을 볼 것. 린터의 규칙은 그 도구가 설명함
note-chore-contract = chore 로 연결된 계약: { $contract } (인수 기준을 요구하지 않음)
note-broad-covers = 최상위 폴더 전체 이상을 덮는 계약: { $contract } → { $pattern }
note-manual-criterion = 사람이 확인할 기준: { $contract } { $criterion }
note-empty-test-unsupported = rein.toml 의 `[markers]` 에 `assertion` 이 없어, 짝지어진 테스트가 무엇을 단언하는지 알 수 없음 → 리뷰에서 확인할 것
note-empty-test-unlocated = `test_files` 에서 찾지 못해 단언이 있는지 알 수 없는 테스트:
    { $tests }
note-empty-test-beside = 단언이 하나도 없는 테스트. 짝지어진 다른 테스트를 찾지 못해 기준을 채운 것으로 두었음 → 리뷰에서 확인할 것:
    { $tests }
note-bootstrap = base 브랜치에 아직 rein.toml 이 없어 이 변경의 것으로 판정했고, 계약은 요구하지 않음 → rein.toml 을 꼼꼼히 리뷰할 것
note-policy-change = 정책만 바꾸는 변경이라 새 정책만 점검했고, 선언된 검사는 돌리지 않음 → 돌려 보려면 `rein verify dev` 를 쓸 것. 정책 파일:
    { $policy }
note-human-review = 사람 리뷰 필요(파일 { $count }개):
    { $paths }
note-not-enforced = rein.toml 에 따르면 판정과 리뷰를 모두 요구하는 서버가 없음(`[enforce] server = false`) → 병합하기 전에 둘 다 직접 확인할 것
note-tests-gone = 사람 리뷰 필요: 사라진 테스트 { $count }개, 검사 { $check } → 이름을 바꾼 것인지 지운 것인지 확인할 것. 병합한 뒤에는 base 브랜치에서 `rein escapes --update-baseline` 을 실행할 것:
    { $tests }
note-tests-behind = 사람 리뷰 필요: base 브랜치의 기준선에는 있지만 여기서 돌지 않은 테스트 { $count }개, 검사 { $check }. 브랜치가 갈라진 뒤 추가됐거나 여기서 지운 것 → base 를 합쳐 확인할 것:
    { $tests }
note-check-gone = 사람 리뷰 필요: 기준선에 테스트 { $count }개가 있는데 rein.toml 에 그 테스트 검사가 없음: { $check }. 테스트가 사라져도 알 수 없음 → 검사를 되살리거나, 없앤 것이 맞으면 base 브랜치에서 `rein escapes --update-baseline` 을 실행할 것
note-escape-source-gone = 사람 리뷰 필요: 기준선에 탈출구 { $count }개가 있는데 rein.toml 에 그 출처가 없음: { $source }. 새로 생겨도 알 수 없음 → 되살리거나, 없앤 것이 맞으면 base 브랜치에서 `rein escapes --update-baseline` 을 실행할 것
note-no-baseline = 테스트 기준선이 없는 검사: { $check }. 테스트가 사라지거나 새로 건너뛰어도 알 수 없음(지금 건너뛴 테스트 { $skipped }개) → base 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일만 PR 로 낼 것
note-no-baseline-yet = 테스트 기준선이 없는 검사: { $check }. 테스트가 사라지거나 새로 건너뛰어도 알 수 없음(지금 건너뛴 테스트 { $skipped }개) → 이 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일을 rein.toml 과 함께 커밋할 것
note-no-escape-baseline = 탈출구 기준선이 없음: { $source }. 새로 생겨도 알 수 없음 → base 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일만 PR 로 낼 것
note-no-escape-baseline-yet = 탈출구 기준선이 없음: { $source }. 새로 생겨도 알 수 없음 → 이 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일을 rein.toml 과 함께 커밋할 것
note-baseline-old = 기준선에 없는 테스트 { $count }개, 검사 { $check }. 나중에 사라져도 알 수 없음 → 이 변경을 병합한 뒤 base 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일만 PR 로 낼 것
note-baseline-old-yet = 기준선에 없는 테스트 { $count }개, 검사 { $check }. 나중에 사라져도 알 수 없음 → 이 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일을 rein.toml 과 함께 커밋할 것
note-baseline-change = 사람 리뷰 필요: 기준선에서 빠진 테스트 { $dropped }개, 이전 기준선 없이 받아들인 건너뜀 { $skipped }개, 검사 { $check }:
    { $tests }
note-escape-baseline-new = 사람 리뷰 필요: 처음 만든 기준선이 탈출구 { $count }개를 받아들임, 출처 { $source }:
    { $escapes }
note-escape-baseline-renamed = 사람 리뷰 필요: 처음 만든 기준선이 탈출구 { $count }개를 받아들임, 출처 { $source }. 이 변경이 없앤 기준선도 있음: { $gone }. 같은 검사의 ID 를 바꾼 것이면 둘을 견주지 않았으니 직접 견줄 것:
    { $escapes }
note-escape-baseline-gone = 사람 리뷰 필요: 이 변경이 탈출구 기준선을 없앰, 출처 { $source }. 새로 생겨도 알 수 없고, 다음 기준선은 그때 있는 것을 모두 받아들임
note-debt = 기준선이 받아들인 건너뜀 { $count }개, 검사 { $check } → `rein escapes` 로 볼 것
note-waived = 유효한 예외, 만료일 { $expires } ({ $rule }, 검사 { $check }, 승인 { $approved_by }): { $reason }
    { $covers }
note-sarif-below = `fail_on` 보다 낮아 세지 않은 결과 { $count }개, 검사 { $check }
note-suppression-unsupported = 어떤 결과가 억제됐는지 결과 파일에 적지 않는 검사: { $check }. 새로 억제해도 알 수 없음
note-skip-marker-unsupported = rein.toml 의 `[markers]` 에 `skip` 이 없음. 소스에서 꺼 두고 건너뜀으로 보고하지 않는 테스트는 알 수 없음
note-escape-edited = 사람 리뷰 필요: 기준선이 받아들인 탈출구 { $count }개의 줄이 고쳐졌거나 다른 파일로 옮겨짐, 출처 { $source }:
    { $escapes }
note-nothing-changed = 견준 것과 다른 데가 없어 판정할 변경이 없음: { $base } → rein 이 견주는 브랜치에 바로 커밋했다면 `--base` 로 그전 커밋을 적을 것. 병합된 것을 모든 검사로 보려면 `--all` 을 쓸 것
note-whole-tree = 변경이 아니라 커밋 전체를 판정함: { $commit } → 계약은 묻지 않았음
arg-baseline-not-at-base = 코드가 base 브랜치와 다름(경로 { $count }개). 기준선에는 병합된 테스트만 적어야 함 → 최신 base 브랜치로 옮겨 가 다시 실행할 것:
    { $paths }
arg-baseline-check-failed = 통과하지 못한 검사: { $check } → 기준선을 바꾸지 않음
arg-baseline-ignored = git 이 무시하는 경로라 기준선을 함께 쓸 수 없음: { $path } → .gitignore 에서 뺄 것. 무시할 것은 .rein/out/ 뿐임
arg-baseline-interrupted = 중단됨. 기준선은 바뀌지 않음: { $path }
arg-baseline-unwritable = 쓸 수 없는 파일: { $path } → { $detail }{ $count ->
        [0] {""}
       *[other] {" "}(이미 바뀐 파일: { $replaced } → 원인을 고치고 다시 실행하거나 git 으로 되돌릴 것)
    }
arg-baseline-no-tests = rein.toml 에 kind = "test" 나 `results.sarif` 인 검사도, `[markers]` 의 `skip` 도 없어 쓸 기준선이 없음
redteam-none = 레드팀 사례가 없음 → 막혀야 하는 변경을 redteam/<이름>/case.patch 와 redteam/<이름>/expect.toml 에 적고 커밋할 것
redteam-unknown = 마지막 커밋에 없는 레드팀 사례: { $name }
redteam-uncommitted = 사례는 마지막 커밋으로 돌리는데, 그것과 다른 파일이 있음 → 먼저 커밋할 것:
    { $paths }
redteam-invalid = 쓸 수 없는 레드팀 사례: { $name } → { $detail }
redteam-patch = 마지막 커밋에 맞지 않는 레드팀 사례의 패치: { $name } → 다시 만들 것: { $detail }
redteam-already = 아무것도 증명하지 못하는 레드팀 사례: { $name } → 패치 없이도 같은 규칙이 막음({ $rules }). 저장소가 먼저 통과하게 하거나 다른 규칙을 기대할 것
redteam-no-verdict = `rein verify` 가 판정을 내지 못한 레드팀 사례: { $name } → { $detail }
redteam-interrupted = 중단됨. 남은 레드팀 사례는 돌리지 않음
redteam-leftover = 지울 수 없는 임시 폴더: { $path } → 직접 지울 것: { $detail }
start-answer-missing = 물어볼 사람이 없어 아무것도 쓰지 않음 → 옵션으로 답할 것: { $options }
start-answer-none = 물어볼 사람이 없어 아무것도 쓰지 않음 → `--test` 와 `--test-results` 를 함께 주거나 `--lint` 를 줄 것. 셋 다 주어도 됨. 무엇을 검사할지 정하는 파일은 `--human`, 정책을 리뷰할 사람은 `--owner` 로 적을 것. 모르면 사람에게 물을 것
start-no-check = 검사가 하나는 있어야 하는데 테스트가 없음 → 린트 명령을 적거나, Ctrl-C 로 멈추고 처음부터 다시 할 것
start-no-commit = 아직 커밋이 하나도 없어 기준선을 견줄 곳이 없음 → 지금 있는 것을 커밋할 것
start-command-empty = 명령이 비어 있음: { $option }
start-command-quote = 명령에 닫지 않은 따옴표가 있음: { $command }
start-command-shell = 셸이 있어야 하는 명령임(`{ $char }`): { $command } → rein 은 셸 없이 프로그램을 실행함. 명령을 저장소의 스크립트 파일로 옮기고 그 스크립트를 적을 것. 글자 그대로의 뜻이면 작은따옴표로 감쌀 것
start-results = 이름으로 결과 형식을 알 수 없음: { $path } → JUnit 파일(.xml)이나 `rein schema test-results` 형식의 파일(.json)을 적을 것
start-results-taken = 검사는 돌기 전에 이전 결과를 지우는데, 결과가 아닌 파일이 이미 있음: { $path } → 다른 이름을 적거나 이 파일을 옮길 것
start-results-tracked = 결과 파일은 돌 때마다 새로 쓰는데 git 이 추적하고 있음: { $path } → 다른 이름을 적거나, 이 파일에 `git rm --cached` 를 실행하고 커밋할 것
start-not-ignored = 저장소 최상위의 .gitignore 에 적어도 git 이 무시하지 않는 경로: { $path } → .gitignore 파일들에서 `!` 로 시작하는 줄을 찾을 것. 그대로 두면 테스트를 돌릴 때마다 파일이 바뀐 것으로 보임
start-file-ignored = git 이 무시해서 다른 사람은 받지 못하는 파일: { $path } → .gitignore 에서 뺄 것
start-baseline-incomplete = 기준선은 있지만 들어 있지 않은 검사: { $checks } → `rein escapes --update-baseline` 을 실행할 것
start-owner = CODEOWNERS 에 적을 수 없는 주인: { $owner } → @계정, @조직/팀, 이메일 주소 중 하나로 적을 것
start-enforce-owner = 아무것도 쓰지 않음: ruleset 은 주인의 리뷰를 요구하는데 주인을 적은 CODEOWNERS 가 없음 → `--owner @계정` 을 줄 것. 혼자 쓰는 저장소라면 `--no-owner-review` 를 줄 것
start-hook-foreign = 다른 훅이나 훅 관리 도구가 이 훅을 맡고 있음: { $path } → push 전에 이 줄을 `#!/bin/sh` 바로 아래에서 가장 먼저 실행하게 할 것: { $line }. 훅 관리 도구를 쓴다면 도구가 만들어 내는 파일이 아니라 그 도구의 설정에 적을 것
start-hooks-off = `core.hooksPath` 가 비어 있어 git 이 훅을 하나도 돌리지 않음 → `git config --show-origin core.hooksPath` 로 설정한 곳을 찾아 `git config --unset core.hooksPath` 로 지울 것. 개인 설정에 있으면 `--global` 을 붙일 것
start-hook-disabled = rein 을 부르는 훅이지만 실행 권한이 없어 git 이 건너뜀: { $path } → 이 파일에 `chmod +x` 를 실행할 것
start-hook-no-base = 훅은 origin/HEAD, main, master 중 하나와 견주는데 아무것도 없음 → 기본 브랜치를 받아 올 것: `git remote set-branches --add origin <브랜치>`, `git fetch`, 그다음 `git remote set-head origin --auto`
start-unwritable = 쓸 수 없는 파일: { $path } → { $detail }
init-comment-recipes = 도구별 예시:
    https://github.com/jongyunha/rein/tree/main/docs/ko/recipes
init-comment-version = CI 는 정확한 버전만 받는다.
init-comment-human = rein 이 기본으로 넣는 것에 더해 사람이 리뷰하는 파일. 테스트 도구와 린터의 설정,
    검사가 부르는 스크립트를 적는다.
init-comment-server = rein 이 확인하지 않고, 사람이 적는 값이다. true 는 판정과 리뷰 없이는
    병합하지 못하게 서버가 막는다는 뜻이다. false 인 동안에는 강제하는 것이
    없다고 판정마다 말한다.
init-comment-exit = 0 이 아닌 종료 코드는 모두 테스트 실패로 본다. 도구가 자기 오류에 다른 코드를
    쓰면 적는다: exit = { "{" } pass = [0], fail = [1], error = [2] { "}" }
init-comment-secrets = rein 은 비밀값을 찾지 않는다. SARIF 를 쓰는 도구를 검사로 더할 수 있다. 예:
note-version-range = rein.toml 이 버전 범위를 씀({ $required }). CI 에서는 정확한 버전이 필요함

## 사람용 출력.

redteam-is-blocked = 막힘       { $name }
redteam-gets-through = 막지 못함  { $name }: 기대 { $expected }, 실제 { $got }
verdict-0 = 통과
verdict-1 = 위반
verdict-2 = 도구 오류
verdict-3 = 판정 불가
verdict-dev = 판정 아님(dev 는 지적만 보여 줌)
status-pass = 통과
status-fail = 실패
status-error = 오류
status-skipped = 건너뜀
status-timeout = 시간초과
criterion-passed = 통과
criterion-failed = 실패
criterion-open = 열림
criterion-manual = 사람 확인
criterion-unknown = 모름
link-new = 새 계약
link-trailer = 트레일러
link-flag = --contract
skip-reason-not-changed = 바뀌지 않음
header-run = rein verify { $profile }  실행 { $run_id }  모드={ $mode }  base={ $base } (merge-base { $merge_base })  rein={ $version }
warn-unsupported-lang = 경고: 지원하지 않는 언어 "{ $lang }", 영어로 표시
tests-count = 테스트 { $count }개
render-unreadable = 읽을 수 없는 파일: { $path } → { $detail }
render-unknown-schema = 이 rein 이 읽을 수 없는 summary 스키마 버전: { $version } ({ $path }) → 맞는 rein 버전을 쓸 것

## `rein contract`.

contract-created = `covers`, 기준, spec.md 를 채운 뒤 `rein contract status` 로 확인할 것
contract-write-failed = 쓸 수 없는 경로: { $path } → { $detail }
contract-spec-template =
    # { $contract }

    <!--
    이 주석 아래에 무엇이, 누구를 위해, 왜 바뀌는지 적는다. 그다음
    acceptance.toml 의 `covers` 와 기준을 채운다.

    약한 계약인지 점검한다: 게으른 구현이 무엇을 돌려주고도 이 계약을
    만족할 수 있나?
    -->
contract-status-none = 이 변경에 연결된 계약이 없음
contract-status-evidence = 실행 { $run_id } ({ $profile }) 기준. 그 뒤로 바뀐 것이 없음
contract-status-no-evidence = 지금 파일에 대한 판정 기록이 없음 → `rein verify fast` 를 실행할 것

## `rein escapes`.

escape-accepted = 받아들임
escape-waived = 예외
escape-new = 새것
escapes-none = 건너뛰거나 억제한 것이 없음
escapes-unmeasured = 그 실행에서 재지 않아 건너뛰거나 억제한 것을 알 수 없음: { $checks } → `full` 프로필의 검사는 `rein verify full` 로 돌릴 것. `when_changed` 가 있는 검사는 해당 파일이 바뀌어야 돌고, `[markers]` 는 `test_files` 에 맞는 파일이 있어야 한다
escapes-run-failed = 지금 파일에 대한 마지막 실행이 도구 오류로 끝나 건너뛰거나 억제한 것을 알 수 없음 → `rein render .rein/out/summary.json` 으로 원인을 보고, 고친 뒤 `rein verify fast` 를 실행할 것
markers-undeclared = rein.toml 에 `[markers]` 가 없어 시험해 볼 패턴이 없음
markers-group = [[markers]] #{ $number }
markers-pattern = { $kind } { $pattern } (걸린 줄: { $count })
markers-searched = `test_files` 에 맞는 파일 { $count }개를 지금 작업 폴더의 rein.toml 로 찾아봄. 판정이 아님
escapes-evidence = 실행 { $run_id } ({ $profile }) 기준. 그 뒤로 바뀐 것이 없음
baseline-updated = 테스트 기준선, 검사 { $source }: 더한 테스트 { $added }개, 뺀 테스트 { $dropped }개
baseline-updated-escapes = 탈출구 기준선, 출처 { $source }: 더한 것 { $added }개, 뺀 것 { $dropped }개
baseline-refused = 받아들이지 않은 건너뛴 테스트 { $count }개. `[[waiver]]` 가 있거나 다시 돌아야 함:
baseline-refused-escapes = 받아들이지 않은 것 { $count }개. `[[waiver]]` 가 있거나 없어져야 함:
baseline-next = 바뀐 파일만 PR 로 낼 것: { $paths }
baseline-next-yet = 바뀐 파일을 rein.toml 과 함께 커밋할 것: { $paths }

## `rein rules`.

effect-0 = 고지
effect-1 = 위반 (1)
effect-2 = 오류 (2)
effect-3 = 판정 불가 (3)
rules-effect = 효과: { $effect }
rules-why = 이유: { $text }
rules-fix = 고치는 법: { $text }
rules-check = 검사: { $check }
rules-review-only = 검사: 없음, 사람이 리뷰에서 지킴
rules-docs = 더 보기: { $docs }

## `rein init`.

ask-test = 테스트를 돌리는 명령은? 없으면 비워 둔다.
    셸 없이 실행할 명령 하나. 예: sh tools/test.sh
ask-test-results = 그 명령이 결과를 쓰는 파일은? 저장소 최상위 폴더에서 본 경로로 적는다.
    JUnit XML(.xml)이나 `rein schema test-results` 형식(.json).
ask-lint = 코드를 린트하는 명령은? 없으면 비워 둔다.
    종료 코드가 0 이 아니면 변경을 막으므로, 지금 통과해야 한다.
ask-human = 이 명령들이 무엇을 검사할지 정하는 파일은? 도구의 설정, 명령이 부르는 스크립트 등.
    이 파일을 바꾸면 사람이 리뷰한다. 쉼표로 나누고, `**` 는 모든 폴더를 뜻한다.
    없으면 비워 둔다.
ask-owner = 정책이 바뀌면 누가 리뷰하나? @계정이나 @조직/팀.
    CODEOWNERS 에 모든 파일의 주인으로 적는다. 서버가 리뷰를 요구할 수 없으면 비워 둔다.
    그러면 판정마다 강제하는 것이 없다고 말한다.
doctor-ok = 정상
doctor-advice = 권고
doctor-problem = 문제
doctor-version = rein.toml 이 요구하는 rein 버전임: { $version }
doctor-policy = 정책의 앞뒤가 맞음
doctor-program = `{ $program }` 프로그램의 위치: { $path }
doctor-program-no-interpreter = 스크립트의 첫 줄이 부르는 프로그램이 없음: { $interpreter } → 설치하거나 첫 줄을 고칠 것. Windows 줄바꿈으로 저장했다면 LF 로 바꿀 것. 대상 스크립트: { $path }
doctor-program-not-executable = 실행 권한이 없는 프로그램: { $path } → 이 파일에 `chmod +x` 를 실행하거나 rein.toml 을 고칠 것
doctor-on = {" "}(정책의 출처: { $base })
doctor-base = 변경을 견줄 브랜치: { $base }
doctor-base-none = 견줄 브랜치가 없음(origin/HEAD, main, master 모두 없음) → 기본 브랜치를 받아 올 것: `git remote set-branches --add origin <브랜치>`, `git fetch`, 그다음 `git remote set-head origin --auto`. 원격이 없으면 여기와 `rein verify` 에 `--base` 로 브랜치를 적을 것
doctor-base-unknown = 없는 base: { $base } → `git branch --all` 에 나오는 브랜치를 적을 것
doctor-no-commit = 아직 커밋이 하나도 없어 견줄 것이 없음 → 지금 있는 것을 커밋할 것
doctor-results = 검사가 쓰는 파일을 git 이 무시함
doctor-results-seen = 검사가 쓰는 파일이 git 에 보여, 돌 때마다 소스가 바뀐 것으로 보임 → .gitignore 에 이 줄을 넣을 것: { $line }
doctor-baseline = 기준선이 필요한 검사는 모두 기준선에 있음
doctor-baseline-incomplete = 기준선에 없는 검사: { $checks }. 여기서 테스트가 사라져도 모를 수 있음 → 코드가 base 브랜치와 같은 곳에서 `rein escapes --update-baseline` 을 실행할 것
doctor-hook = `git push` 가 rein 을 먼저 부름: { $path }
doctor-hook-none = `git push` 가 rein 을 부르지 않음 → `rein setup` 을 실행할 것
doctor-hook-other = 다른 훅이나 훅 관리 도구가 맡고 있어 rein 을 부르는지 알 수 없음: { $path } → push 전에 이 줄을 `#!/bin/sh` 바로 아래에서 가장 먼저 실행하게 할 것: { $line }. 훅 관리 도구를 쓴다면 도구가 만들어 내는 파일이 아니라 그 도구의 설정에 적을 것
doctor-end-0 = 여기서 rein 이 도는 데 막는 것이 없음
doctor-end-1 = 아직 여기서 rein 이 제대로 돌지 않음 → 위의 문제를 모두 풀 것
setup-created = 훅을 만듦: { $path }. 이제 `git push` 는 올릴 커밋에 `rein verify fast` 를 먼저 돌리고, 통과하지 못하면 멈춤. 저장소를 복제할 때마다 한 번씩 할 것
setup-kept = pre-push 훅이 이미 rein 을 부름: { $path }
setup-not-on-path = PATH 에 `rein` 이 없어 push 가 모두 실패함 → PATH 에 넣을 것
setup-other-on-path = git 훅이 부르는 것은 지금 이 rein 이 아니라 PATH 에서 먼저 잡히는 다른 파일임: { $path } → rein 이 아니라 이름만 같은 프로그램이면 PATH 에서 rein 의 폴더를 앞에 둘 것. 그대로 두면 push 를 아무것도 판정하지 않음
hook-not-judged = rein: 지금 체크아웃한 커밋이 아니라서 판정하지 않음: { $refs }
hook-only-head = rein: 무엇을 올리든 HEAD 를 판정함
hook-nothing-to-compare = rein: 여기서 아는 원격 브랜치가 아직 없어 견줄 것이 없음. 검사 결과만 의미가 있음
init-measuring = 첫 기준선을 만들려고 검사를 한 번 돌리는 중 ...
init-agents = AGENTS.md 가 이미 있고 `rein verify` 이야기가 없음 → 아래 내용을 넣을 것:
init-created = 만든 파일: { $paths }
init-changed = 줄을 더한 파일: { $paths }
init-kept = 이미 있어서 그대로 둔 파일: { $paths }
init-unused = 해당하는 파일이 이미 있어서 쓰이지 않은 옵션: { $options } → rein.toml 이나 CODEOWNERS 를 직접 고칠 것
init-claude = Claude Code 를 쓴다면: CLAUDE.md 를 읽으므로 그 파일에 `@AGENTS.md` 한 줄을 넣을 것
init-server-on = rein.toml 에 `server = true` 로 적었지만 rein 이 서버를 설정하지는 않음 → 서버의 브랜치 규칙에서 `rein verify full` 을 돌리는 검사와 주인(CODEOWNERS)의 리뷰를 필수로 할 것. 그 전까지는 `server = false` 로 적을 것
init-server-off = 주인을 적지 않아 rein.toml 에 `server = false` 로 적음. 판정 없이 병합해도 막는 것이 없음
init-base = `--base { $base }` 옵션이 있어야 base 를 찾을 수 있음 → `rein verify` 에도 같은 옵션을 쓰고 AGENTS.md 의 명령에도 넣을 것. 복제한 저장소라면 `git remote set-head origin --auto` 를 실행하면 필요 없음
init-settle = 파일은 썼지만 정책이 아직 맞지 않음 → 위의 문제를 풀고 `rein check self` 가 0 으로 끝나는지 본 뒤 모두 함께 커밋할 것
init-owner-late = CODEOWNERS 는 생겼지만 rein.toml 은 아직 `server = false` 임 → 서버가 판정과 리뷰를 요구하게 한 뒤 `true` 로 바꿀 것
init-enforce = GitHub 의 설정은 바꾸지 않음 → 검사에 필요한 도구를 설치하는 단계를 { $workflow } 파일에 넣고, 이 파일들을 병합한 뒤, { $ruleset } 파일을 가져올 것: Settings → Rules → Rulesets → New ruleset → Import a ruleset. 비공개 저장소는 GitHub 유료 플랜이 있어야 함
init-enforce-review = GitHub 에서는 자기 PR 을 승인할 수 없음 → 에이전트는 따로 만든 계정으로 PR 을 열게 할 것. 계정이 하나뿐이면 아무것도 병합할 수 없으므로, ruleset 파일을 지우고 `--no-owner-review` 로 다시 실행할 것
init-enforce-alone = ruleset 은 판정만 요구하고 리뷰는 요구하지 않음. 정책을 바꾸는 PR 도 아무도 보지 않은 채 병합될 수 있음
init-enforce-alone-state = rein.toml 의 `server = false` 는 그대로 둘 것. `true` 는 리뷰까지 필수라는 뜻이라, rein 이 CODEOWNERS 를 요구하게 됨
init-enforce-alone-stated = rein.toml 의 `server = true` 는 리뷰까지 필수라는 뜻임 → `server = false` 로 적을 것
init-enforce-other = 이미 있던 ruleset 이 이 옵션으로 만드는 것과 다름: { $ruleset } → 지우고 다시 실행하거나, 가져오기 전에 무엇을 요구하는지 읽어 볼 것
init-enforce-stated = rein.toml 의 `server = true` 는 ruleset 을 가져와야 사실이 됨. 가져오지 않을 거라면 `server = false` 로 적을 것
init-enforce-state = rein.toml 에는 `server = false` 로 적혀 있음 → ruleset 을 가져온 뒤 그것만 담은 PR 로 `true` 로 바꿀 것
init-again = 아직 끝나지 않음 → 위의 문제를 풀고 `{ $command }` 명령을 다시 실행할 것. 다시 묻지 않고 있는 파일은 그대로 두므로, 잘못 적은 명령은 rein.toml 에서 고칠 것
init-next = 다음: 이 파일들을 읽어 보고 함께 커밋할 것. 이 파일들만 담은 PR 로 내도 됨. 검사는 언제든 `rein verify dev` 로 돌릴 수 있음
    저장소를 복제한 사람마다 `rein setup` 을 한 번 실행하면 push 전에 판정함. rein 이 돌지 않으면 `rein doctor` 가 까닭을 말함
    첫 계약을 쓰는 법: https://github.com/jongyunha/rein/blob/main/docs/ko/contracts.md
init-next-policy = 다음: 이 파일들을 읽어 보고, 정책만 먼저 따로 PR 로 병합할 것: { $paths }
init-next-rest = rein.toml 이 이미 병합돼 있어 계약이 필요함 → `rein contract new server --chore` 로 만들고 `covers` 에 이 파일들을 적을 것: { $paths }

# 무엇이 틀렸는지. 위의 글과 이 부분의 다른 글에서 $detail 자리에 들어간다.
why-raw = { $text }
why-named = { $name }: { $detail }
why-line = { $line }행: { $detail }
why-check = 검사 "{ $check }": { $detail }
why-waiver = [[waiver]] { $number }번째: { $detail }
why-pattern = 패턴 "{ $pattern }": { $detail }
why-results = results "{ $path }": { $detail }
why-version = rein = "{ $version }": { $detail }
why-format = 형식이 다름. 필요한 형식: { $expected }, 적힌 형식: { $found }
why-empty = 비어 있음
why-list-empty = 비워 둘 수 없음: { $name }
why-character = 쓸 수 없는 글자: `{ $character }`
why-slashes = `/` 로 시작하거나 끝날 수 없고 `//` 도 쓸 수 없음
why-dots = `.` 과 `..` 은 쓸 수 없음
why-double-star = `**` 는 `/` 사이에 혼자 있어야 함
why-white-space = 빈칸과 탭이 아닌 공백 문자가 있음
why-segments = `/` 사이가 비었거나 `.` 또는 `..` 임
why-matches-all = 빈 줄에도 맞아서 모든 줄에 맞는 패턴: `{ $pattern }`
why-comment = 주석으로 읽을 수 없음: `{ $comment }`. `//` 처럼 줄 주석을 여는 글자(최대 { $max }자)나, `/*…*/` 처럼 블록 주석의 두 끝 사이에 `…` 를 넣은 것이어야 함
why-check-twice = 검사 id 가 겹침: "{ $check }"
why-check-id = 검사 id 는 <범위>:<이름> 꼴이어야 함(소문자, 숫자, '-'). 적힌 값: "{ $check }"
why-program-empty = program 이 비어 있음
why-cwd-outside = cwd 는 저장소 안의 상대 경로여야 함. 적힌 값: "{ $cwd }"
why-no-cwd = cwd 에 적힌 폴더가 없음: { $cwd }
why-rule-id = rule 은 AREA-KIND-001 꼴이어야 함. 적힌 값: "{ $rule }"
why-placeholder = 모르는 자리표시자: { $name }
why-test-needs-results = kind = "test" 에는 results = {"{"} junit = "..." {"}"} 또는 {"{"} test_results = "..." {"}"} 가 있어야 함
why-sarif-needs-results = sarif 를 쓰려면 results = {"{"} sarif = "..." {"}"} 가 있어야 함
why-results-need-sarif = results.sarif 를 쓰려면 sarif = {"{"} rule_prefix = "...", fail_on = ["error"] {"}"} 가 있어야 함
why-results-both = results 에는 junit 과 test_results 중 하나만 적어야 함
why-results-none = results 에는 junit, test_results, sarif 중 하나 이상을 적어야 함
why-results-outside = results 는 저장소 안의 파일이어야 함. 적힌 값: "{ $path }"
why-results-git = results 는 .git 안을 가리킬 수 없음. 적힌 값: "{ $path }"
why-exit-twice = 둘 이상의 목록에 있는 종료 코드: { $code }
why-timeout = timeout 은 <숫자>s|m|h 꼴이고 24h 까지임. 적힌 값: "{ $timeout }"
why-sarif-prefix = sarif.rule_prefix 는 대문자와 숫자여야 하고 CORE 와 REIN 은 쓸 수 없음. 적힌 값: "{ $prefix }"
why-fail-on = sarif.fail_on 에는 note, warning, error 중 하나 이상을 적어야 함
why-markers-empty = [[markers]] 를 하나 이상 적거나 markers 항목을 지운다
why-markers-no-files = [markers] test_files 에는 패턴을 하나 이상 적어야 함
why-markers-nothing = [markers] 에는 assertion 과 skip 중 하나 이상이 있어야 함
why-prefix-shape = [rules] prefix 는 대문자로 시작하는 대문자와 숫자 2~10자여야 함. 적힌 값: "{ $prefix }"
why-prefix-core = [rules] prefix 에 "CORE" 는 쓸 수 없음. rein 자신의 규칙이 쓰는 이름임
why-prefix-taken = [rules] prefix 가 다른 검사의 rule_prefix 와 같음: "{ $prefix }", 검사 "{ $check }"
why-waiver-rule = 예외를 둘 수 없는 규칙: "{ $rule }". 둘 수 있는 규칙: { $known }
why-waiver-other = { $rule } 예외에 적을 항목: { $name }. 적을 수 없는 항목: { $other }
why-waiver-no-check = check 를 적지 않는 규칙: { $rule }
why-waiver-sarif = results.sarif 가 있는 검사로 선언돼 있지 않음: "{ $check }"
why-waiver-test = kind = "test" 인 검사로 선언돼 있지 않음: "{ $check }"
why-waiver-names = 하나 이상 적어야 하고 빈 값은 쓸 수 없음: { $name }
why-waiver-quotes = rein 이 보여 준 그대로 작은따옴표 안에 적어야 함: { $name }. 이름 안의 줄바꿈은 \n 으로 나옴
why-waiver-id = rein 이 보여 준 ID 전체({ $shape })를 적어야 하고 패턴은 쓸 수 없음. 적힌 값: "{ $id }"
why-expires = expires 는 2027-01-31 같은 날짜여야 함. 적힌 값: "{ $date }"
why-run-and-skipped = 돌린 테스트와 건너뛴 테스트 양쪽에 있음: `{ $test }`, 검사 `{ $check }`
why-not-an-escape = rein 이 보여 주는 탈출구의 꼴이 아님: `{ $escape }`
why-test-without-name = 이름 없는 테스트가 있음. suite: "{ $suite }"
why-sarif-version = SARIF 버전이 다름. 필요한 버전: { $expected }, 적힌 버전: { $found }
why-sarif-no-runs = runs 가 비어 있어 분석한 것이 없음
why-sarif-failed = 도구가 실패했다고 적음(executionSuccessful = false)
why-sarif-tool-error = 도구가 자기 오류를 적어서 빠진 결과가 있을 수 있음
why-sarif-external = 결과가 다른 파일에 있고, rein 은 그런 파일을 읽지 않음
why-sarif-no-results = results 가 없는 run 이 있어 분석이 끝나지 않은 것임
why-sarif-no-rule = 규칙 이름이 없는 결과가 있음
why-junit-doctype = DOCTYPE 은 쓸 수 없음
why-junit-unclosed = 요소가 다 닫히기 전에 파일이 끝남
why-junit-end-tag = 열리지 않은 요소를 닫음
why-junit-no-suite = testsuites 도 testsuite 도 없음
why-junit-two-roots = 최상위 요소가 둘 이상임
why-junit-root = 최상위 요소가 테스트 모음이 아님: { $name }
why-junit-no-name = 이름 없는 testcase 가 있음
why-junit-counts = 실패 수는 있는데 실패한 테스트가 적혀 있지 않음. suite: "{ $suite }"
why-junit-text = 최상위 요소 밖에 글이 있음
why-codeowners-size = 3 MB 이상이라 GitHub 이 읽지 않음
why-owner = @user, @org/team, 이메일 중 어느 것도 아님: "{ $owner }"
why-contract-id = 폴더 이름은 a-z, 0-9, `-` 1~64자이고 `-` 로 시작할 수 없음. 지금 이름: "{ $name }"
why-covers-empty = covers 에는 패턴을 하나 이상 적어야 함
why-spec-empty = spec.md: 제목 아래에 무엇을 바꾸는지 적어야 함
why-no-criterion = feature 에는 [[criterion]] 이 하나 이상 있어야 함
why-criterion-id = 기준 id 는 AC-001 꼴이어야 함. 적힌 값: "{ $criterion }"
why-criterion-text = text 가 비어 있는 기준: { $criterion }
why-criterion-twice = 두 번 쓴 기준 id: "{ $criterion }" (대소문자, `-` 와 `_` 는 구별하지 않음)
why-not-a-contract = acceptance.toml 과 spec.md 가 있는 계약 폴더가 아님
why-missing = 파일이 없거나 git 이 무시함
why-link = 심볼릭 링크임
why-never-closed = 여기서 시작한 것이 닫히지 않음
why-closed-by-list = 여기서 시작한 것이 목록의 항목 안에 있는데 그 항목이 { $end }행에서 끝남. 그 전에 닫거나 그 줄을 들여 쓸 것
why-underlined = 이 규칙은 이렇게 적을 것: "## { $heading }"
why-repo-rule-id = 규칙 ID 는 { $example } 꼴이어야 함. 적힌 값: "{ $id }"
why-no-title = ID 뒤에 제목이 없음: { $id }
why-unknown-field = 모르는 항목: "{ $name }", 규칙 { $id }. 쓸 수 있는 항목: { $known }
why-field-twice = 두 번 적은 항목: "{ $name }", 규칙 { $id }
why-field-missing = 빠진 항목: `- { $name }: ...`, 규칙 { $id }
why-rule-twice = 이미 있는 규칙: { $id }, { $first }행
why-not-a-file = 보통 파일이 아님
why-not-a-folder = 폴더가 아님: { $path }
why-not-checked-out = sparse checkout 에서 빠져 있음
why-ignored = git 이 무시함
why-in-git = git 폴더 안에 있음
why-tracked = git 이 추적하므로 결과 파일이 아님
why-no-result = 이 검사의 결과 파일이 아니라서 rein 이 지우지 않음: { $detail }
why-no-file = 파일이 없음: { $path }
why-case-link = 링크이거나 서브모듈임: { $path }
why-case-no-folder = `repo` 에 적힌 폴더가 마지막 커밋에 없음: { $path }
why-case-exit = `exit` 는 1, 2, 3 중 하나여야 함. 사례는 막혀야 하기 때문임
why-case-rules = `rules` 에는 막는 규칙을 적어야 함
why-case-spelling = 이렇게 적을 것: { $id }. 적힌 값: { $written }
why-case-note = 고지라서 아무것도 막지 않는 규칙: { $id }
why-case-contract = `contract` 가 계약 ID 가 아님
why-case-repo = `repo` 는 fixtures/small 같은 이 저장소의 폴더여야 함
why-no-such-rule = 없는 규칙: { $id }
why-not-a-rule-id = 규칙 ID 가 아님: "{ $id }"
