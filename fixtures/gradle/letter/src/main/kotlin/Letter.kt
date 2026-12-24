package letter

import greeting.greet

fun letter(name: String, text: String): String = "${greet(name)}\n\n$text\n"
