package greeting

fun greet(name: String): String {
    require(name.isNotBlank()) { "a greeting needs a name" }
    return "Hello, $name!"
}
