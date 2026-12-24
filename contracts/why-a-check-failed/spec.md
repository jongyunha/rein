# 검사가 왜 실패했는지 보여 주기

검사가 실패해도 결과 파일에 이유가 없으면 판정은 검사 이름과 폴더만 말했다(이슈 17). 이유는 검사가 이미 `stderr.log` 에 적어 두었는데, 에이전트는 판정이 말하는 것만 보고 움직이고, CI 에서는 로그를 따로 내려받아야 한다.

    [CORE-CHECK-001] Check app:build failed (exit code 1)
        .rein/out/run-…/checks/app_build/stderr.log
            error: DATABASE_HOST is not set

- 두 로그를 모두 보여 준다. stderr 에는 경고만 있고 이유는 stdout 에 적는 도구가 많다.
- 실패를 말하는 두 규칙(`CORE-CHECK-001`, `CORE-RUN-001`)뿐 아니라 돌았는데 답을 내지 못한 검사 모두에 붙인다. 컴파일이 깨지면 "결과 파일 없음"이 되는데, 이유는 역시 로그에만 있다.
- 비밀값을 가린 로그에서 읽고, 제어 문자를 뺀 뒤 다시 가린다.

하지 않는 것: 로그에서 이유로 보이는 줄 고르기. 도구마다 다르고, rein 은 도구를 모른다.
