package letter

import org.junit.jupiter.api.Assertions.assertTrue
import org.junit.jupiter.api.DisplayName
import org.junit.jupiter.api.Test

class LetterTest {
    @Test
    @DisplayName("greeting::AC-003 a letter starts with the greeting")
    fun startsWithTheGreeting() {
        assertTrue(letter("Ada", "All is well.").startsWith("Hello, Ada!\n"))
    }

    @Test
    fun `keeps the text`() {
        assertTrue(letter("Ada", "All is well.").endsWith("All is well.\n"))
    }
}
