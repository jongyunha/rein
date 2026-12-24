# Kotlin with Gradle, Kotest and JUnit

An example to copy, not a promise: rein knows nothing about Gradle, Kotest or
JUnit. CI judges a small project with exactly this `rein.toml` on Linux, macOS and
Windows. It has two modules: one is tested with Kotest, the other with JUnit.

## What you need

- `rein` ([Install](../../../README.md#install)), a JDK, and the Gradle wrapper
  (`gradlew`) in git.
- At least one commit on `main`, and tests that pass.
- `.gradle/`, `.kotlin/` and `build/` in `.gitignore`. Otherwise each run looks
  like a change.

## Start

Save the `rein.toml` below, then let rein create the rest. It keeps the file and
asks for nothing that is in it. Write your own account:

```sh
rein init --owner @you
```

The file says nothing about `[enforce]`, and that means: the server refuses to
merge without a verdict and a review. Until [GitHub](../github.md) is set up, add
that section with `server = false`.

Or let rein write a simple `rein.toml` as well. It does not know the skip markers
of Kotest and JUnit then:

```sh
rein init --test "./gradlew test --continue --no-build-cache" --test-results "**/build/test-results/test/*.xml" --human "gradlew,gradlew.bat,gradle/**,gradle.properties,**/*.gradle.kts,buildSrc/**,**/io/kotest/provided/**" --owner @you
```

A test proves a criterion if its name starts with the contract and the criterion.
In Kotest that is the name itself, in JUnit the `@DisplayName`:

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

## The complete rein.toml

```toml
rein = "=0.1.1"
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

## What to watch out for

- Gradle ends in 1 for a failed test and for a build that failed. rein cannot tell
  them apart, so code that does not compile ends in 1 as well. If no module wrote
  results, rein ends in 3: nothing was tested.
- rein deletes the results of the last run. Gradle notices and runs the tests
  again, instead of calling them `UP-TO-DATE`.
- One `f:` or `ftest` in Kotest skips all other tests of that class. rein blocks
  that, as it blocks `xtest` and `@Disabled`. A test that was skipped before you
  started with rein goes into the baseline.
- The patterns see one line at a time. `enabled =` may also be a parameter of your
  own code. If that gets in the way, narrow the pattern: `rein.toml` is yours.
  `rein escapes --markers` shows what each pattern finds.
- A build file can leave tests out. That is why people own all of them, also in
  the modules. With Groovy use `**/*.gradle` instead of `**/*.gradle.kts`.
- `test_files` names Kotlin only. For tests in Java add `**/src/test/**/*.java`.
- `gradle test` runs the task `test` of each module. Other test tasks, such as
  `integrationTest`, need a check of their own with their own `results`.
