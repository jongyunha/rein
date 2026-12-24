# Gradle 레시피

Kotlin 저장소에 rein 을 붙이려면 Gradle 의 결과 위치와 Kotest·JUnit 의 표기를 직접 알아내야 했다(이슈 5). 복사해서 쓸 `rein.toml` 과 설명을 더한다.

예제는 모듈 둘이고, 하나는 Kotest, 하나는 JUnit 으로 시험한다. 레시피의 `rein.toml` 은 예제의 것과 같고 CI 가 그 예제를 판정한다(AC-062).

Gradle 래퍼에는 실행 파일(jar)이 들어 있어 이 저장소에 두지 않는다. 예제를 돌릴 때 만든다.

알려진 한계: `[markers]` 는 한 줄씩 본다. 여러 줄에 나눠 쓴 표기나 빌드 파일에서 시험을 거르는 설정은 찾지 못한다. 빌드 파일은 사람이 소유하고, 사라진 시험은 기준선이 알아챈다.

하지 않는 것: rein 이 Gradle, Kotest, JUnit 을 아는 것. Groovy 빌드 파일, Android, Kotlin Multiplatform 의 예제.
