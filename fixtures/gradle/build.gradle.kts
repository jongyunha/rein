plugins {
    kotlin("jvm") version "2.5.0" apply false
}

subprojects {
    apply(plugin = "org.jetbrains.kotlin.jvm")

    repositories { mavenCentral() }

    tasks.withType<Test>().configureEach { useJUnitPlatform() }
}
