# Python 과 pytest

복사해서 쓰는 예시이고 호환성을 약속하지 않는다. rein 은 pytest 를 모른다.
아래 `rein.toml` 을 그대로 쓰는 작은 프로젝트를 CI 가 Linux, macOS, Windows 에서
판정한다.

## 필요한 것

- PATH 에 있는 `rein`([설치](../../../README.ko.md#설치)) 과 `pytest`. 가상 환경을
  쓰면 먼저 활성화한다.
- `main` 에 커밋 하나 이상, 그리고 통과하는 테스트.
- `.gitignore` 에 `__pycache__/` 와 `/.pytest_cache/`. 없으면 돌 때마다 소스가
  바뀐 것으로 보인다.

## 시작하기

아래의 `rein.toml` 을 저장하고 나머지는 rein 이 만들게 한다. 한국어로 쓰려면
저장할 때 `lang` 을 `"ko"` 로 바꾼다. rein 은 그 파일을 그대로 두고, 거기 적힌 것은
묻지 않는다. 계정은 자기 것으로 적는다:

```sh
rein init --owner @you
```

이 파일에는 `[enforce]` 가 없다. 판정과 리뷰가 없으면 서버가 병합을 거절한다는
뜻이다. [GitHub](../github.md) 의 설정을 마칠 때까지는 `[enforce]` 에
`server = false` 를 적어 둔다.

간단한 `rein.toml` 까지 rein 이 쓰게 할 수도 있다. 그러면 pytest 의 종료 코드와
건너뛰기 표지는 들어가지 않는다:

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human "pyproject.toml,pytest.toml,.pytest.toml,pytest.ini,.pytest.ini,tox.ini,setup.cfg,**/conftest.py" --owner @you
```

## 다 갖춘 rein.toml

```toml
rein = "=0.1.0"
lang = "en"

[ownership]
# All of them can change what pytest runs and reports.
human = [
  "pyproject.toml",
  "pytest.toml",
  ".pytest.toml",
  "pytest.ini",
  ".pytest.ini",
  "tox.ini",
  "setup.cfg",
  "**/conftest.py",
]

[[check]]
id = "python:test"
program = "pytest"
args = ["--junitxml=out/junit.xml"]
kind = "test"
results = { junit = "out/junit.xml" }
# 1: a test failed. 5: no test was found. Anything else judges nothing.
exit = { pass = [0, 5], fail = [1], error = [] }
timeout = "5m"

[markers]
test_files = ["tests/**/*.py"]
skip = ['\bpytest\.mark\.(skip|skipif|xfail)\b', '\bpytest\.skip\(']
assertion = ['^\s*assert\b', '\bpytest\.raises\(']
comment = ["#"]
```

## 조심할 것

- pytest 는 테스트를 하나도 찾지 못하면 5 로 끝난다. 위의 `rein.toml` 은 그것을
  도구가 잘 돈 것으로 보고, rein 이 3 으로 답한다. 테스트가 없으면 판정할 수
  없기 때문이다.
- 불러올 수 없는 테스트 파일이 있으면 pytest 는 2 로 끝나고 rein 도 2 로 답한다.
  아무것도 판정하지 못했다는 뜻이다. 자기 변경부터 본다.
- `conftest.py` 는 모든 테스트의 동작을 바꿀 수 있다. 그래서 하위 폴더의 것까지
  사람이 소유한다.
- `test_files` 에는 `tests` 폴더가 적혀 있다. 테스트가 다른 곳에 있으면 고친다.
  맞는 파일이 없으면 rein 은 3 으로 끝난다.
- `uv` 나 `poetry` 를 쓰면 pytest 를 띄우는 도구를 적는다: `program = "uv"`,
  `args = ["run", "pytest", "--junitxml=out/junit.xml"]`. 잠금 파일을 먼저
  커밋한다. 없으면 첫 실행이 소스를 바꾼 것으로 보인다.
