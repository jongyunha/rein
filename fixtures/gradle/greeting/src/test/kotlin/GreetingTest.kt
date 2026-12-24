package greeting

import io.kotest.assertions.throwables.shouldThrow
import io.kotest.core.spec.style.FunSpec
import io.kotest.matchers.shouldBe

class GreetingTest : FunSpec({
    test("greeting::AC-001 greets by name") {
        greet("Ada") shouldBe "Hello, Ada!"
    }

    test("greeting::AC-002 needs a name") {
        shouldThrow<IllegalArgumentException> { greet(" ") }
    }
})
