# Kotlin과 Gradle, Kotest, JUnit

그대로 복사해서 쓸 수 있는 예시입니다. rein이 Gradle, Kotest, JUnit을 따로 지원하는 것은 아니므로
앞으로의 호환성은 보장하지 않습니다. 다만 아래 `rein.toml`을 그대로 사용하는 작은 프로젝트를
Linux, macOS, Windows의 CI에서 계속 판정하고 있습니다. 이 프로젝트에는 모듈이 두 개 있으며, 하나는
Kotest로, 다른 하나는 JUnit으로 테스트합니다.

## 준비물

- `rein`([설치](../../../README.ko.md#설치)), JDK, git에 커밋된 Gradle 래퍼(`gradlew`)
- 커밋이 하나 이상 있는 `main` 브랜치와 통과하는 테스트
- `.gitignore`의 `.gradle/`, `.kotlin/`, `build/`. 없으면 실행할 때마다 소스가 바뀐 것으로
  판단합니다.

## 시작하기

아래의 `rein.toml`을 저장하고, 나머지 파일은 rein으로 만드세요. 한국어로 사용하려면 저장할 때
`lang`을 `"ko"`로 바꾸세요. rein은 이 파일을 고치지 않으며, 파일에 이미 적힌 내용은 묻지
않습니다. `@you`는 자신의 계정으로 바꾸세요.

```sh
rein init --owner @you
```

이 파일에는 `[enforce]`가 없습니다. 판정과 리뷰가 없으면 서버가 병합을 막는다는 뜻입니다.
[GitHub](../github.md) 설정을 마칠 때까지는 `[enforce]`에 `server = false`를 적어 두세요.

간단한 `rein.toml`까지 rein으로 만들 수도 있습니다. 이 경우 Kotest와 JUnit에서 건너뛴 테스트를 찾는
설정은 포함되지 않습니다.

```sh
rein init --test "./gradlew test --continue --no-build-cache" --test-results "**/build/test-results/test/*.xml" --human "gradlew,gradlew.bat,gradle/**,gradle.properties,**/*.gradle.kts,buildSrc/**,**/io/kotest/provided/**" --owner @you
```

테스트 이름이 계약과 기준의 이름으로 시작하면 그 기준을 증명하는 테스트로 인정됩니다. Kotest에서는
테스트 이름에, JUnit에서는 `@DisplayName`에 적습니다.

```kotlin
test("greeting::AC-001 greets by name") {
    greet("Ada") shouldBe "Hello, Ada!"
}

@Test
@DisplayName("greeting::AC-003 a letter starts with the greeting")
fun startsWithTheGreeting() {
    assertTrue(letter("Ada", "All is well.").startsWith("Hello, Ada!\n"))
}
```

## 전체 rein.toml

```toml
rein = "=0.1.0"
lang = "en"

[ownership]
# All of them can change what Gradle runs and reports.
human = [
  "gradlew",
  "gradlew.bat",
  "gradle/**",
  "gradle.properties",
  "**/*.gradle.kts",
  "buildSrc/**",
  "**/io/kotest/provided/**",
]

[[check]]
id = "gradle:test"
program = "./gradlew"
# --continue: a failure in one module leaves the tests of the others running.
# --no-build-cache: a cache would bring back old results.
args = ["test", "--continue", "--no-build-cache"]
kind = "test"
results = { junit = "**/build/test-results/test/*.xml" }
timeout = "10m"

[markers]
test_files = ["**/src/test/**/*.kt"]
skip = [
  # x… skips, f… runs nothing else.
  '\b[xf]([Cc]ontext|[Gg]iven|[Ww]hen|[Tt]hen|[Aa]nd|test|describe|it|should|expect|feature|scenario)\s*[({]',
  '(^|\()\s*"(!|f:)[^"]',
  '\benabled(If|OrReasonIf)?\s*=([^=]|$)',
  '@([\w.:]+[.:])?(Ignored?|DoNotDiscover|Requires(Tag|Platform)|(Disabled|Enabled)\w*)\b',
  '\bassum(e|ing)[A-Z]\w*\(',
  '\bTestAbortedException\b',
]
assertion = ['\bshould[A-Z]\w*', '\bassert\w*(<.+>)?\s*[({]', '\bfail\(']
comment = ["//", "/*…*/"]
```

## 주의할 점

- Gradle은 테스트가 실패해도, 빌드가 실패해도 1로 끝납니다. rein은 둘을 구분할 수 없으므로
  컴파일되지 않는 코드도 1로 끝납니다. 결과를 남긴 모듈이 하나도 없으면 테스트가 실행되지 않은
  것이므로 rein은 3으로 끝납니다.
- rein은 실행하기 전에 지난 결과를 지웁니다. 그래서 Gradle은 테스트를 `UP-TO-DATE`로 건너뛰지 않고
  다시 실행합니다.
- Kotest에서 `f:`나 `ftest`를 하나만 써도 그 클래스의 나머지 테스트를 모두 건너뜁니다. rein은
  `xtest`, `@Disabled`와 마찬가지로 이런 변경을 막습니다. rein을 도입하기 전부터 건너뛰던 테스트는
  기준선에 기록됩니다.
- 패턴은 한 줄씩 확인합니다. `enabled =`는 직접 작성한 코드의 매개변수일 수도 있습니다. 이 때문에
  불편하다면 `rein.toml`의 패턴을 더 좁게 고치세요. 패턴마다 어떤 줄을 찾는지는
  `rein escapes --markers`로 확인할 수 있습니다.
- 빌드 파일에서 테스트를 제외할 수도 있습니다. 그래서 모듈에 있는 것까지 모두 사람이 리뷰해야 하는
  파일로 지정했습니다. Groovy를 사용한다면 `**/*.gradle.kts` 대신 `**/*.gradle`을 적으세요.
- `test_files`에는 Kotlin 파일만 지정되어 있습니다. Java로 작성한 테스트가 있으면
  `**/src/test/**/*.java`를 추가하세요.
- `gradle test`는 각 모듈의 `test` 작업을 실행합니다. `integrationTest`처럼 따로 만든 테스트 작업은
  별도의 검사로 선언하고 `results`도 따로 적어야 합니다.
