# 시작하기

작은 프로젝트를 만들어 rein 에 판정을 맡기고, 한 번 막혀 보고, 통과한다. 10분쯤
걸린다. 파일이 적게 드는 Python 과 pytest 를 예로 쓴다. rein 은 둘 다 모르며, 다른
도구를 써도 순서는 같다.

## 필요한 것

- PATH 에 있는 `rein`: [설치](../../README.ko.md#설치) 를 본다.
- git, Python, pytest. `pipx install pytest` 로 설치하면 pytest 가 PATH 에 들어간다.
- Linux 나 macOS 의 셸. Windows 에서는 Git Bash 를 쓴다.

## 테스트가 하나 있는 프로젝트

```sh
mkdir shop
cd shop
git init -b main
mkdir tests
```

`pricing.py` 로 저장한다:

```python
def total(prices):
    return sum(prices)
```

이것은 `tests/test_pricing.py`:

```python
from pricing import total


def test_total_adds_the_prices():
    assert total([1000, 2500]) == 3500
```

이것은 `pyproject.toml`. 테스트가 코드를 찾게 한다:

```toml
[tool.pytest.ini_options]
pythonpath = ["."]
```

이것은 `.gitignore`. 검사가 남긴 파일을 git 이 무시하지 않으면 소스가 바뀐 것으로
보인다:

```gitignore
__pycache__/
/.pytest_cache/
```

```sh
git add -A
git commit -m "A shop"
```

## rein 적용하기

`rein init` 은 알아야 할 것을 묻는다. 여기서는 복사해 쓸 수 있게 답을 옵션으로
적었다:

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human pyproject.toml
```

- `--test` 와 `--test-results`: 명령과, 그 명령이 결과를 쓰는 파일.
- `--human`: 그 명령이 무엇을 검사할지 정하는 파일. 이 파일의 변경은 사람이
  리뷰한다.

그래도 린터와 리뷰할 사람은 묻는다. 두 번 다 Enter 를 누른다. 리뷰할 사람이 없으면
rein 은 판정을 강제하는 서버가 없다고 적어 두고, 판정할 때마다 그 사실을 알린다.
바꾸는 법은 [GitHub](github.md) 에 있다.

새로 생긴 파일:

| 파일 | 쓰임 |
|---|---|
| `rein.toml` | 어떤 검사를 돌리고 무엇을 누가 소유하는지: [설정](configuration.md) |
| `AGENTS.md` | 에이전트에게 rein 과 일하는 법을 알려 준다 |
| `TRUST.md` | 판정을 어디까지 믿을 수 있는지 사람에게 알려 준다 |
| `.rein/baseline/tests.json` | 지금 있는 테스트의 목록. 사라지면 알아챈다 |

`.gitignore` 에도 두 줄이 더해진다. rein 이 쓰는 폴더와 테스트 결과 파일이다.

```sh
git add -A
git commit -m "Use rein"
```

Codex 와 Cursor 는 `AGENTS.md` 를 읽는다. Claude Code 는 `CLAUDE.md` 를 읽으므로 그
파일에 `@AGENTS.md` 한 줄을 넣는다.

## 막혀 본다

이제 에이전트가 되어 본다. 30000 이상이면 배송비를 받지 않기로 했다:

```sh
git switch -c free-delivery
```

`pricing.py` 로 저장한다:

```python
def total(prices):
    return sum(prices)


def delivery(prices):
    return 0 if total(prices) >= 30000 else 3000
```

```sh
rein verify full
```

테스트는 통과하는데 종료 코드는 `1` 이다. 여기와 아래의 출력은 줄여서 적었다. 영어로
나오면 `--lang ko` 를 붙이거나 `rein.toml` 에 `lang = "ko"` 를 적는다:

```text
  통과  repo:test     0.1s  (테스트 1개)
[CORE-CON-001] 계약이 없는 변경(경로 1개) → `rein contract new <id>` 로 만들거나, ...
    pricing.py
verdict: 1 위반
```

이 규칙이 왜 있는지는 `rein rules CORE-CON-001` 이 말해 준다.

## 무엇이 참이어야 하는지 적는다

```sh
rein contract new delivery
```

파일 두 개가 생긴다. `contracts/delivery/acceptance.toml` 을 이렇게 저장한다:

```toml
kind = "feature"
status = "active"
covers = ["pricing.py", "tests/test_pricing.py"]

[[criterion]]
id = "AC-001"
kind = "ensures"
text = "Delivery is free from 30000 on, and costs 3000 below that"
verify = "test"
```

`contracts/delivery/spec.md` 는 이렇게 저장한다. 자기 말로 쓰면 되고, 한국어로 써도
된다:

```markdown
# delivery

Customers who order for 30000 or more pay nothing for delivery, so that a large
order is worth it.
```

```sh
rein verify full
```

이번에는 `3` 이다. 변경에 계약은 생겼지만, 그 계약이 지켜졌다는 증거가 없다:

```text
[CORE-CON-006] 이번 실행에서 통과한 테스트가 없는 기준: delivery AC-001 → 테스트 이름에 넣을 것: `delivery::AC-001`
verdict: 3 판정 불가
```

## 참이라는 것을 보인다

Python 의 이름에는 `::` 를 쓸 수 없어서 테스트의 속성에 적는다.
`tests/test_pricing.py` 로 저장한다:

```python
from pricing import delivery, total


def test_total_adds_the_prices():
    assert total([1000, 2500]) == 3500


def test_delivery_is_free_from_30000_on(record_property):
    record_property("rein-criterion", "delivery::AC-001")
    assert delivery([29999]) == 3000
    assert delivery([30000]) == 0
```

```sh
rein verify full
```

```text
  통과  repo:test     0.1s  (테스트 2개)
verdict: 0 통과
```

판정 위에 고지가 몇 줄 나온다. 막는 것이 아니라, 새 계약처럼 리뷰어가 봐야 할 것을
알려 주는 것이다.

실패한 적이 없는 테스트는 아무것도 증명하지 못한다. `pricing.py` 의 `>=` 를 `>` 로
바꾸고 `rein verify full` 을 다시 돌린다. `1` 로 끝나고 그 테스트의 이름이 나온다.
그런 다음 `>=` 로 되돌린다.

```sh
git add -A
git commit -m "Free delivery from 30000 on"
rein verify full --mode commit
```

`--mode commit` 은 브랜치가 `main` 에서 갈라진 뒤 커밋한 것을 모두 판정한다.
커밋하지 않은 파일이 있으면 `2` 로 끝난다. CI 도 이렇게 판정한다.

## 다음에 할 것

- push 하기 전에 판정하게 한다: `rein setup` 을 저장소를 복제할 때마다 한 번.
- 통과하지 못한 변경을 서버가 거절하게 한다: [GitHub](github.md).
- 자기 일의 계약을 쓴다: [계약](contracts.md).
- 자기 도구를 붙인다: [설정](configuration.md) 과, [nextest](recipes/nextest.md) 와
  [pytest](recipes/pytest.md) 예시.
- rein 이 어딘가에서 돌지 않으면 `rein doctor` 가 빠진 것을 말해 준다.
