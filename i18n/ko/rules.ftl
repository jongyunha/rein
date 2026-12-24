## 코어 규칙의 설명. 규칙마다 키가 셋이다: 지켜지는 것, 이유, 고치는 법. 변수는 쓰지 않는다.

rule-core-cfg-001-title = rein.toml 이 있고 올바르며 항상 도는 검사를 선언한다
rule-core-cfg-001-why = 설정이 올바르지 않으면 무엇을 검사할지 정할 수 없고, 오타가 판정을 조용히 약하게 만들면 안 된다.
rule-core-cfg-001-fix = 메시지가 가리키는 곳을 고친다. 프로필마다 `when_changed` 없는 검사가 하나 이상 있어야 한다.

rule-core-cfg-002-title = 실행하는 rein 이 rein.toml 이 요구하는 버전이다
rule-core-cfg-002-why = 버전이 다르면 같은 변경을 다르게 판정할 수 있어, CI 는 정확한 버전 하나만 받는다.
rule-core-cfg-002-fix = rein.toml 의 `rein` 에 적힌 버전을 설치하거나, 정책만 바꾸는 PR 로 그 값을 고친다.

rule-core-cfg-003-title = rules.md 를 읽을 수 있고 rein.toml 과 맞는다
rule-core-cfg-003-why = 아무 검사도 지키지 않는 규칙이나 설명이 없는 규칙은 보호하는 것처럼 보이기만 한다.
rule-core-cfg-003-fix = rules.md 의 항목이나 rein.toml 의 검사를 고치고 `rein check self` 로 확인한다.

rule-core-git-001-title = 이 폴더에서 git 이 동작한다
rule-core-git-001-why = 무엇이 바뀌었는지는 git 으로 알기 때문에, git 이 없으면 판정할 것이 없다.
rule-core-git-001-fix = git 을 설치하거나, 저장소 안에서 실행하거나, git 이 알린 문제를 고친다.

rule-core-git-002-title = commit 모드는 깨끗한 작업 폴더를 판정한다
rule-core-git-002-why = 판정은 커밋에 대한 것인데, 커밋에 없는 파일이 결과를 바꿀 수 있다.
rule-core-git-002-fix = 나온 파일을 커밋하거나 stash 하거나 ignore 한다. 아직 작업 중이면 `--mode worktree` 를 쓴다.

rule-core-git-003-title = base 브랜치와 공통 조상을 찾을 수 있다
rule-core-git-003-why = 변경은 base 와 다른 부분이므로, base 가 없으면 무엇을 판정할지 알 수 없다.
rule-core-git-003-fix = base 브랜치를 받거나 `--base` 로 지정한다. CI 에서는 전체 기록을 받는다(fetch-depth: 0).

rule-core-git-004-title = git 이 모든 수정을 알려 준다
rule-core-git-004-why = 수정을 알리지 않도록 git 에 표시된 파일은 고쳐도 아무에게도 보이지 않는다.
rule-core-git-004-fix = `git update-index --no-assume-unchanged --no-skip-worktree <경로>` 로 표시를 지운다.

rule-core-run-001-title = 모든 검사가 시작하고 끝나고 기록을 남긴다
rule-core-run-001-why = 고장 난 검사는 코드가 좋은지 나쁜지 아무것도 말해 주지 않는다.
rule-core-run-001-fix = 검사의 로그를 읽고 도구나 설정을 고친 뒤 다시 실행한다.

rule-core-run-002-title = 모든 검사가 제한 시간 안에 끝난다
rule-core-run-002-why = rein 이 검사를 멈췄으므로 어떻게 끝났을지 알 수 없다.
rule-core-run-002-fix = 왜 멈추거나 느린지 찾는다. 정말 필요한 시간이면 rein.toml 의 `timeout` 을 늘린다. rein.toml 은 따로 낸 PR 로 고쳐 먼저 병합한다.

rule-core-run-003-title = 모든 검사가 선언한 결과 파일을 쓴다
rule-core-run-003-why = 종료 코드가 0 이어도 읽을 수 있는 결과가 없으면 아무것도 검사하지 않았을 수 있다.
rule-core-run-003-fix = 도구가 선언한 파일을 쓰게 하거나 rein.toml 의 `results` 경로를 고친다. rein.toml 은 따로 낸 PR 로 고쳐 먼저 병합한다.

rule-core-run-004-title = 테스트 검사가 테스트를 하나 이상 실행한다
rule-core-run-004-why = 테스트가 하나도 돌지 않은 실행은 코드가 어떻든 통과한다.
rule-core-run-004-fix = 도구가 테스트를 찾지 못하게 만든 필터, 경로, 설정을 고친다.

rule-core-run-005-title = 판정하는 동안 소스가 바뀌지 않는다
rule-core-run-005-why = 도중에 파일이 바뀌면 어느 한 상태의 코드도 온전히 검사한 것이 아니다.
rule-core-run-005-fix = `rein verify` 중에는 편집하지 않고, 검사가 만드는 파일은 git 이 무시하게 한다.

rule-core-run-006-title = 모든 검사의 프로그램이 설치돼 있다
rule-core-run-006-why = 시작할 수 없는 검사는 아무것도 검사하지 않은 것이다.
rule-core-run-006-fix = 프로그램을 설치하거나 PATH 에 넣거나 rein.toml 의 `program` 을 고친다. rein.toml 은 따로 낸 PR 로 고쳐 먼저 병합한다.

rule-core-run-007-title = `test_files` 의 패턴에 맞는 파일이 하나 이상 있다
rule-core-run-007-why = 여기에 오타가 있으면 건너뛰기 표지와 빈 테스트를 찾는 일이 조용히 꺼진다.
rule-core-run-007-fix = rein.toml 만 고치는 PR 로 `[markers]` 의 `test_files` 를 바로잡는다.

rule-core-run-008-title = 모든 검사가 판정을 내린다
rule-core-run-008-why = 검사가 rein.toml 의 `exit.undecided` 에 적힌 코드로 끝났다. 코드가 맞는지 틀렸는지 말하지 않은 것이다.
rule-core-run-008-fix = 검사의 로그를 읽고 서버처럼 검사에 필요한 것을 되살린 뒤 다시 실행한다. 이것 때문에 코드를 고치지 않는다.

rule-core-check-001-title = 선언한 검사가 모두 통과한다
rule-core-check-001-why = 변경이 이 검사를 통과해야 한다고 저장소가 정했다.
rule-core-check-001-fix = 지적 아래나 로그에서 검사가 남긴 말을 읽고 코드를 고친다.

rule-core-sarif-001-title = 린터가 `fail_on` 수준으로 지적한 것이 없다
rule-core-sarif-001-why = 이 수준의 문제는 병합하지 않는다고 저장소가 정했다.
rule-core-sarif-001-fix = 지적이 가리키는 코드를 고친다. 함께 나온 ID 는 도구의 규칙이다.

rule-core-test-001-title = 모든 테스트가 통과한다
rule-core-test-001-why = 실패한 테스트는 누군가 기대던 동작을 코드가 더는 하지 않는다는 뜻이다.
rule-core-test-001-fix = 코드를 고친다. 동작을 바꾸려는 것이 맞을 때만 테스트를 고친다.

rule-core-test-002-title = 변경이 테스트를 많이 잃지 않는다
rule-core-test-002-why = 테스트를 통과시키는 가장 쉬운 방법은 테스트를 지우는 것이다.
rule-core-test-002-fix = 되살리거나, 그 이름을 적은 예외를 먼저 병합한다. 예외가 없으면 chore 는 하나도 잃을 수 없다.

rule-core-test-003-title = 새로 건너뛰는 테스트가 없다
rule-core-test-003-why = 건너뛴 테스트는 통과처럼 보이지만 아무것도 확인하지 않는다.
rule-core-test-003-fix = 테스트가 돌게 하거나, 이유와 만료일이 있는 예외를 먼저 병합한다.

rule-core-test-004-title = 테스트 기준선이 받아들이는 건너뜀은 늘지 않는다
rule-core-test-004-why = 기준선은 갚아 나가는 빚이지 더해 가는 목록이 아니다.
rule-core-test-004-fix = `skipped` 에서 그 테스트를 뺀다. 한동안 건너뛰어야 하면 예외를 쓴다.

rule-core-test-005-title = 없는 테스트가 어디로 갔는지 알 수 있다
rule-core-test-005-why = base 의 기준선에 나중에 들어온 테스트라, 여기서 지웠는지 아직 없는 것인지 알 수 없다.
rule-core-test-005-fix = base 브랜치를 합치고 다시 판정한다.

rule-core-esc-001-title = 새로 억제한 린트 결과가 없다
rule-core-esc-001-why = 억제 주석은 고치지 않고도 린터를 통과하게 만든다.
rule-core-esc-001-fix = 코드를 고치고 억제를 지우거나, 예외를 먼저 병합한다.

rule-core-esc-002-title = 테스트를 건너뛰는 표지가 소스에 새로 생기지 않는다
rule-core-esc-002-why = 이런 테스트를 아예 보고하지 않는 도구도 있어, 표지가 유일한 흔적이다.
rule-core-esc-002-fix = 표지를 지워 테스트가 돌게 하거나, 예외를 먼저 병합한다.

rule-core-esc-003-title = 탈출구 기준선이 받아들이는 것은 늘지 않는다
rule-core-esc-003-why = 기준선은 갚아 나가는 빚이지 더해 가는 목록이 아니다.
rule-core-esc-003-fix = 새로 넣은 항목을 뺀다. 한동안 필요하면 예외를 쓴다.

rule-core-wvr-001-title = 만료된 예외가 없다
rule-core-wvr-001-why = 끝나는 날이 지켜지지 않으면 예외는 영원히 남는다.
rule-core-wvr-001-fix = 정책만 바꾸는 PR 로 만료일을 다시 정하거나 예외를 지운다.

rule-core-con-001-title = 바뀐 파일은 모두 연결된 계약에 든다
rule-core-con-001-why = 계약이 무엇을 위한 변경인지 말해 주어야, 그대로 됐는지 다른 사람이 볼 수 있다.
rule-core-con-001-fix = `rein contract new` 로 만들거나, 병합된 계약을 트레일러로 연결하거나, `covers` 를 넓힌다. 이미 병합된 계약이면 따로 낸 PR 로 먼저 넓힌다.

rule-core-con-002-title = 병합된 계약은 따로 낸 PR 로만 고친다
rule-core-con-002-why = 코드와 그 기준을 함께 고칠 수 있으면 무엇이든 통과시킬 수 있다.
rule-core-con-002-fix = 계약을 고치는 부분만 따로 PR 로 내어 먼저 병합한다.

rule-core-con-003-title = 기준에 짝지어진 테스트는 무언가를 단언한다
rule-core-con-003-why = 빈 테스트는 기준이 지켜지든 아니든 통과한다.
rule-core-con-003-fix = 기준이 말하는 것을 단언한다. 도우미 함수가 단언하면 그 이름을 `assertion` 에 적되, 따로 낸 PR 로 먼저 병합한다.

rule-core-con-004-title = 쓰이는 계약은 모두 읽을 수 있다
rule-core-con-004-why = 읽을 수 없는 계약은 아무것도 요구하지 못한다.
rule-core-con-004-fix = acceptance.toml 이나 spec.md 에서 메시지가 가리키는 곳을 고친다.

rule-core-con-005-title = 트레일러는 base 브랜치의 active 계약을 가리킨다
rule-core-con-005-why = 이름이 틀리면 변경을 견줄 기준이 없어진다.
rule-core-con-005-fix = `Rein-Contract:` 의 ID 를 고치거나, 계약을 먼저 병합하거나 다시 연다.

rule-core-con-006-title = 테스트로 확인하는 기준마다 이번 실행에서 통과한 테스트가 있다
rule-core-con-006-why = 그런 테스트가 없으면 변경이 약속한 일을 하는지 아무도 모른다.
rule-core-con-006-fix = 테스트를 쓰고 이름에 `login::AC-001` 같은 전체 ID 를 넣는다.

rule-core-pol-001-title = 정책은 따로 낸 PR 로만 고친다
rule-core-pol-001-why = 변경이 자기를 판정하는 규칙을 느슨하게 만들면 안 된다.
rule-core-pol-001-fix = 정책 파일만 따로 PR 로 내어 먼저 병합한다.

rule-core-pol-002-title = base 브랜치의 정책을 읽을 수 있다
rule-core-pol-002-why = 모든 변경을 그 정책으로 판정하므로, 깨져 있으면 아무것도 판정할 수 없다.
rule-core-pol-002-fix = 정책 파일만 바꾸는 PR 로 고친다.

rule-core-pol-003-title = 정책 변경에는 base 의 최신 정책과 사람이 리뷰하는 파일이 들어 있다
rule-core-pol-003-why = 따로 보면 괜찮은 정책 변경 둘도 합치면 깨질 수 있다.
rule-core-pol-003-fix = base 브랜치를 합치고 다시 판정한다.

rule-core-pol-004-title = 정책 파일은 읽을 수 있는 보통 파일이다
rule-core-pol-004-why = 링크, git 이 무시하는 파일, 깨진 기준선은 모두에게 같은 내용이라고 할 수 없다.
rule-core-pol-004-fix = 추적되는 올바른 보통 파일로 만든다. sparse checkout 에서 빠졌으면 내려받는다. 기록이 모자라면 fetch-depth: 0 으로 가져온다.

rule-core-own-001-title = 사람이 리뷰해야 하는 파일에는 주인이 있다
rule-core-own-001-why = 서버는 CODEOWNERS 가 누군가를 적은 곳에만 리뷰를 요구한다.
rule-core-own-001-fix = 정책만 바꾸는 PR 로 CODEOWNERS 에 주인을 적는다. rein 을 처음 들이는 변경이면 거기에 함께 적는다. 서버가 리뷰를 강제할 수 없을 때만 `server = false` 를 적는다.

rule-core-own-002-title = CODEOWNERS 의 모든 줄을 이해할 수 있다
rule-core-own-002-why = 서버는 이해하지 못한 줄을 건너뛰고, 그 파일은 조용히 주인을 잃는다.
rule-core-own-002-fix = 메시지가 가리키는 줄을 고친다.

rule-core-arg-001-title = 명령은 쓸 수 있는 것을 가리킨다
rule-core-arg-001-why = rein 은 무엇을 뜻했는지 추측하지 않는다.
rule-core-arg-001-fix = 메시지가 가리키는 ID 나 옵션을 고친다.

rule-core-arg-002-title = 기준선은 base 에서 온전히 끝난 실행으로만 쓴다
rule-core-arg-002-why = 다른 곳에서 만든 기준선은 병합되지 않은 것을 받아들일 수 있다.
rule-core-arg-002-fix = 메시지가 가리키는 것을 고친 뒤, 최신 base 브랜치에서 다시 실행한다. 모든 검사가 통과해야 한다.

rule-core-arg-003-title = 레드팀 사례는 돌릴 수 있고 무엇인가를 증명한다
rule-core-arg-003-why = 돌지 않았거나 변경 없이도 막히는 사례는 규칙에 대해 아무것도 말해 주지 않는다.
rule-core-arg-003-fix = 메시지가 가리키는 사례를 고치고 커밋한 뒤 다시 실행한다.

rule-core-arg-004-title = `rein init` 은 필요한 답을 모두 얻고 파일을 쓸 수 있다
rule-core-arg-004-why = 짐작으로 만든 정책은 엉뚱한 것을 판정하면서도 맞아 보인다.
rule-core-arg-004-fix = 메시지가 묻는 답을 주거나, 메시지가 가리키는 파일의 자리를 비운다.

rule-core-arg-005-title = `--all` 은 병합된 것만 판정한다
rule-core-arg-005-why = 이 판정은 계약을 묻지 않으므로, 아무도 동의하지 않은 변경이 통과할 수 있다.
rule-core-arg-005-fix = `--all` 없이 변경을 판정한다. `--all` 은 base 브랜치나 태그에서, 고친 파일이 없을 때 쓴다.

rule-core-note-001-title = rein.toml 이 rein 버전을 하나로 정하지 않는다
rule-core-note-001-why = 다른 컴퓨터가 다른 버전으로 판정할 수 있고, CI 는 범위를 받지 않는다.
rule-core-note-001-fix = "=0.1.0" 처럼 정확한 버전 하나로 고정한다.

rule-core-note-002-title = chore 로 연결된 변경이다
rule-core-note-002-why = chore 에는 인수 기준이 없어, 무엇을 하는지 테스트로 보일 필요가 없다.
rule-core-note-002-fix = 정말로 동작을 바꾸지 않는지 본다.

rule-core-note-003-title = 계약 하나가 최상위 폴더 전체 이상을 덮는다
rule-core-note-003-why = 계약이 넓을수록 무엇이 바뀌어도 되는지 말해 주는 것이 적다.
rule-core-note-003-fix = 더 적은 경로를 적을 수 있는지 본다.

rule-core-note-004-title = 사람이 확인해야 하는 기준이다
rule-core-note-004-why = 테스트로는 보일 수 없다고 계약이 정했다.
rule-core-note-004-fix = 기준이 말하는 것을 직접 해 보고 리뷰에 남긴다.

rule-core-note-005-title = 기준에 짝지어진 테스트가 아무것도 단언하지 않을 수 있다
rule-core-note-005-why = rein 은 rein.toml 에 적힌 단언을 적힌 파일에서만 찾는다.
rule-core-note-005-fix = 테스트를 직접 읽는다. `[markers]` 에 `assertion` 과 `test_files` 를 적으면 rein 이 찾는다.

rule-core-note-006-title = rein 을 처음 들이는 변경이다
rule-core-note-006-why = base 에 아직 rein.toml 이 없어, 변경이 가져온 것으로 판정했다.
rule-core-note-006-fix = rein.toml 을 꼼꼼히 읽는다. 뒤의 모든 변경을 이것으로 판정한다.

rule-core-note-007-title = 정책만 바꾸는 변경이다
rule-core-note-007-why = 변경이 가져온 정책으로 판정했고, 선언된 검사는 돌리지 않았다.
rule-core-note-007-fix = 새 정책이 전보다 약한지, 그렇다면 왜인지 본다.

rule-core-note-008-title = 사람이 리뷰해야 하는 파일을 바꾼다
rule-core-note-008-why = 검사 결과와 상관없이 사람이 보기로 저장소가 정한 파일이다.
rule-core-note-008-fix = 나온 파일을 직접 읽는다.

rule-core-note-009-title = 이 판정을 강제하는 서버가 없다
rule-core-note-009-why = rein.toml 에 `server = false` 가 있어, 통과하지 않은 변경도 병합될 수 있다.
rule-core-note-009-fix = 병합하기 전에 판정을 직접 확인한다.

rule-core-note-010-title = 기준선에 있던 것이 이제 없다
rule-core-note-010-why = 테스트의 이름이 바뀌었거나 지워졌거나, base 에 나중에 들어왔거나, 그것을 재던 검사가 없어졌다.
rule-core-note-010-fix = 브랜치가 뒤처졌으면 base 를 합치고, 없어지면 안 되는 검사는 되살린다. 없앤 것이 맞을 때만 base 브랜치에서 기준선을 갱신한다.

rule-core-note-011-title = 견줄 기준선이 없다
rule-core-note-011-why = 기준선이 생기기 전에는 사라진 테스트와 새 탈출구가 보이지 않는다.
rule-core-note-011-fix = base 브랜치에서 `rein escapes --update-baseline` 을 실행하고 그 파일만 병합한다. rein.toml 을 처음 넣는 변경이면 그 브랜치에서 실행한다.

rule-core-note-012-title = 기준선이 모르는 테스트가 있다
rule-core-note-012-why = 나중에 사라져도 아무것도 알아채지 못한다.
rule-core-note-012-fix = 이 변경을 병합한 뒤 base 브랜치에서 `rein escapes --update-baseline` 을 실행한다. rein.toml 을 처음 넣는 변경이면 그 브랜치에서 실행한다.

rule-core-note-013-title = 기준선이 받아들이는 것을 바꾸는 변경이다
rule-core-note-013-why = 뒤의 변경을 이것과 견주므로, 여기서 빠진 것은 더는 찾지 않는다.
rule-core-note-013-fix = 나온 항목을 코드와 견준다. 정말 없어졌거나 받아들일 까닭이 있어야 한다. 기준선이 없어지거나 이름이 바뀌었으면 옛 기준선과 견준다.

rule-core-note-014-title = 부채나 예외 덕분에 통과한 것이 있다
rule-core-note-014-why = 누군가 전에 내린 결정으로 확인하지 않는 테스트나 결과다.
rule-core-note-014-fix = 아직 필요한지 본다. `rein escapes` 로 모두 볼 수 있다.

rule-core-note-015-title = 린터가 `fail_on` 보다 낮은 것을 찾았다
rule-core-note-015-why = 이 수준은 막지 않는다고 저장소가 정했다.
rule-core-note-015-fix = 시간이 날 때 검사의 결과 파일에서 본다.

rule-core-note-016-title = 여기서는 볼 수 없는 탈출구가 있다
rule-core-note-016-why = 도구가 알려 주지 않거나 rein.toml 에 적혀 있지 않아, 새로 생겨도 보이지 않는다.
rule-core-note-016-fix = 리뷰에서 살핀다. 꺼 둔 테스트라면 `[markers]` 에 `skip` 을 적는다.

rule-core-note-017-title = 받아들인 탈출구가 고쳐지거나 옮겨졌다
rule-core-note-017-why = 옛것과 짝지었지만, 그 자리에 들어온 새것일 수도 있다.
rule-core-note-017-fix = 나온 줄이 전에 받아들인 바로 그 탈출구인지 본다.

rule-core-note-018-title = 판정할 변경이 없다
rule-core-note-018-why = 커밋이 base 와 같거나 바꾼 것이 없다. 검사는 돌았을 수 있지만 계약은 묻지 않았다.
rule-core-note-018-fix = 브랜치에서 작업하거나, `--base` 로 바꾸기 전의 커밋을 적는다.

rule-core-note-019-title = 병합된 커밋 전체를 판정했다
rule-core-note-019-why = `--all` 은 `when_changed` 와 상관없이 프로필의 모든 검사를 돌린다. 계약은 변경에 딸린 것이라 묻지 않았다.
rule-core-note-019-fix = 할 일이 없다. 변경을 판정하려면 `--all` 을 뺀다.
