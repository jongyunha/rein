# 시작하기

작은 프로젝트를 만들어 rein으로 판정해 보고, 한 번 막힌 다음 통과하는 과정까지 따라 해
봅니다. 10분 정도 걸립니다. 필요한 파일이 적은 Python과 pytest를 예로 들지만, rein은 두
도구를 따로 알지 못합니다. 다른 도구를 써도 순서는 같습니다.

## 준비물

- `rein`: PATH에 있어야 합니다. [설치](../../README.ko.md#설치) 방법을 참고하세요.
- git, Python, pytest: `pipx install pytest`로 설치하면 pytest가 PATH에 추가됩니다.
- Linux나 macOS의 셸: Windows에서는 Git Bash를 사용하세요.

## 테스트가 하나 있는 프로젝트 만들기

```sh
mkdir shop
cd shop
git init -b main
mkdir tests
```

`pricing.py`로 저장하세요.

```python
def total(prices):
    return sum(prices)
```

`tests/test_pricing.py`로 저장하세요.

```python
from pricing import total


def test_total_adds_the_prices():
    assert total([1000, 2500]) == 3500
```

`pyproject.toml`로 저장하세요. 테스트에서 코드를 찾을 수 있게 해 주는 설정입니다.

```toml
[tool.pytest.ini_options]
pythonpath = ["."]
```

`.gitignore`로 저장하세요. 검사하면서 생긴 파일을 git이 무시하지 않으면, rein은 소스가 바뀐
것으로 판단합니다.

```gitignore
__pycache__/
/.pytest_cache/
```

```sh
git add -A
git commit -m "A shop"
```

## rein 적용하기

`rein init`은 필요한 내용을 하나씩 물어봅니다. 여기서는 그대로 복사해 쓸 수 있도록 답을
옵션으로 적었습니다.

```sh
rein init --test "pytest --junitxml=out/junit.xml" --test-results out/junit.xml --human pyproject.toml
```

- `--test`, `--test-results`: 테스트를 실행하는 명령과, 그 명령이 결과를 저장하는 파일입니다.
- `--human`: 테스트 대상을 정하는 설정 파일입니다. 이 파일이 바뀌면 사람이 리뷰해야 합니다.

린터와 리뷰할 사람은 따로 물어봅니다. 지금은 두 번 모두 Enter를 누르세요. 리뷰할 사람을
지정하지 않으면 rein은 판정을 강제하는 서버가 없다고 기록하고, 판정할 때마다 그 사실을 알려
줍니다. 나중에 바꾸는 방법은 [GitHub](github.md) 문서에 있습니다.

다음 파일이 새로 생깁니다.

| 파일 | 용도 |
|---|---|
| `rein.toml` | 실행할 검사와 파일별 담당을 정하는 [설정](configuration.md) |
| `AGENTS.md` | 에이전트에게 rein을 쓰는 방법을 알려 주는 안내 |
| `TRUST.md` | 판정을 어디까지 믿을 수 있는지 사람에게 알려 주는 안내 |
| `.rein/baseline/tests.json` | 현재 테스트 목록. 테스트가 사라지면 알아챌 수 있습니다 |

`.gitignore`에도 rein이 사용하는 폴더와 테스트 결과 파일, 이렇게 두 줄이 추가됩니다.

```sh
git add -A
git commit -m "Use rein"
```

Codex와 Cursor는 `AGENTS.md`를 읽습니다. Claude Code는 `CLAUDE.md`를 읽으므로, 그 파일에
`@AGENTS.md` 한 줄을 추가하세요.

## 막히는 경우 보기

이제 에이전트가 된 것처럼 코드를 바꿔 보겠습니다. 30,000원 이상 주문하면 배송비를 받지 않기로
했다고 가정합니다.

```sh
git switch -c free-delivery
```

`pricing.py`를 이렇게 바꾸세요.

```python
def total(prices):
    return sum(prices)


def delivery(prices):
    return 0 if total(prices) >= 30000 else 3000
```

```sh
rein verify full
```

테스트는 통과했지만 종료 코드는 `1`입니다. 이 문서의 출력은 일부만 줄여서 보여 줍니다. 영어로
나온다면 `--lang ko`를 붙이거나 `rein.toml`에 `lang = "ko"`를 적으세요.

```text
  통과  repo:test     0.1s  (테스트 1개)
[CORE-CON-001] 계약이 없는 변경(경로 1개) → `rein contract new <id>` 로 만들거나, ...
    pricing.py
verdict: 1 위반
```

이 규칙이 왜 필요한지는 `rein rules CORE-CON-001`로 확인할 수 있습니다.

## 무엇이 참이어야 하는지 적기

```sh
rein contract new delivery
```

파일이 두 개 생깁니다. `contracts/delivery/acceptance.toml`을 이렇게 바꾸세요.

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

`contracts/delivery/spec.md`는 이렇게 바꾸세요. 자유롭게 써도 되고, 한국어로 써도 됩니다.

```markdown
# delivery

Customers who order for 30000 or more pay nothing for delivery, so that a large
order is worth it.
```

```sh
rein verify full
```

이번에는 `3`이 나옵니다. 계약은 생겼지만, 계약을 지켰다는 증거가 아직 없기 때문입니다.

```text
[CORE-CON-006] 이번 실행에서 통과한 테스트가 없는 기준: delivery AC-001 → 테스트 이름에 넣을 것: `delivery::AC-001`
verdict: 3 판정 불가
```

## 지켰다는 것을 증명하기

Python에서는 이름에 `::`를 쓸 수 없으므로, 테스트의 속성에 기준을 적습니다.
`tests/test_pricing.py`를 이렇게 바꾸세요.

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

판정 결과 위에 알림이 몇 줄 나옵니다. 통과를 막는 오류가 아니라, 새로 추가한 계약처럼 리뷰어가
확인해야 할 내용입니다.

한 번도 실패한 적이 없는 테스트는 아무것도 증명하지 못합니다. `pricing.py`의 `>=`를 `>`로 바꾸고
`rein verify full`을 다시 실행해 보세요. 실패한 테스트의 이름이 나오고 `1`로 끝납니다. 확인했으면
다시 `>=`로 되돌리세요.

```sh
git add -A
git commit -m "Free delivery from 30000 on"
rein verify full --mode commit
```

`--mode commit`은 브랜치가 `main`에서 갈라진 뒤에 커밋한 내용을 모두 판정합니다. 커밋하지 않은
파일이 있으면 `2`로 끝납니다. CI에서도 이 방식을 사용합니다.

## 다음 단계

- push하기 전에 자동으로 판정하려면 `rein setup`을 실행하세요. 저장소를 새로 복제할 때마다 한
  번씩 실행해야 합니다.
- 통과하지 못한 변경이 병합되지 않게 하려면 [GitHub](github.md) 문서를 보세요.
- 실제 작업에 쓸 계약을 작성하려면 [계약](contracts.md) 문서를 보세요.
- 사용하는 도구를 연결하려면 [설정](configuration.md) 문서와 [Gradle](recipes/gradle.md),
  [nextest](recipes/nextest.md), [pytest](recipes/pytest.md) 예시를 보세요.
- rein이 제대로 실행되지 않으면 `rein doctor`로 무엇이 빠졌는지 확인하세요.
