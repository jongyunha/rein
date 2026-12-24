# Python과 pytest

그대로 복사해서 쓸 수 있는 예시입니다. rein이 pytest를 따로 지원하는 것은 아니므로 앞으로의 호환성은
보장하지 않습니다. 다만 아래 `rein.toml`을 그대로 사용하는 작은 프로젝트를 Linux, macOS,
Windows의 CI에서 계속 판정하고 있습니다.

## 준비물

- PATH에 있는 `rein`([설치](../../../README.ko.md#설치))과 `pytest`. 가상 환경을 사용한다면 먼저
  활성화하세요.
- 커밋이 하나 이상 있는 `main` 브랜치와 통과하는 테스트
- `.gitignore`의 `__pycache__/`와 `/.pytest_cache/`. 없으면 실행할 때마다 소스가 바뀐 것으로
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

간단한 `rein.toml`까지 rein으로 만들 수도 있습니다. 이 경우 pytest의 종료 코드와 건너뛴 테스트를 찾는
설정은 포함되지 않습니다.

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human "pyproject.toml,pytest.toml,.pytest.toml,pytest.ini,.pytest.ini,tox.ini,setup.cfg,**/conftest.py" --owner @you
```

## 전체 rein.toml

```toml
rein = "=0.1.1"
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

## 주의할 점

- 테스트를 하나도 찾지 못하면 pytest는 5로 끝납니다. 위의 `rein.toml`에서는 도구가 정상적으로 끝난
  것으로 처리하지만, 실행된 테스트가 없어 판정할 근거가 부족하므로 rein은 3을 반환합니다.
- 불러올 수 없는 테스트 파일이 있으면 pytest는 2로 끝나고, rein도 판정하지 못했다는 뜻으로 2를
  반환합니다. 먼저 이번에 바꾼 내용을 확인해 보세요.
- `conftest.py`는 모든 테스트의 동작을 바꿀 수 있습니다. 그래서 하위 폴더에 있는 것까지 사람이
  리뷰해야 하는 파일로 지정했습니다.
- `test_files`에는 `tests` 폴더가 지정되어 있습니다. 테스트가 다른 곳에 있으면 경로를 바꾸세요.
  일치하는 파일이 없으면 rein은 3으로 끝납니다.
- `uv`나 `poetry`를 사용한다면 pytest를 실행하는 도구를 적으세요. 예를 들어 `program = "uv"`,
  `args = ["run", "pytest", "--junitxml=out/junit.xml"]`로 설정합니다. 잠금 파일도 먼저 커밋해야
  합니다. 없으면 처음 실행할 때 생기는 파일 때문에 소스가 바뀐 것으로 판단합니다.
