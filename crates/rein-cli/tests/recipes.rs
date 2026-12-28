//! What the patterns of a recipe find in the tests of its tools.

mod common;

mod gradle_recipe {
    use rein_core::config::Config;
    use rein_core::markers::{MarkerGroups, Source, skip_markers};

    use crate::common::rein_root;

    fn markers() -> MarkerGroups {
        let file = rein_root().join("fixtures/gradle/rein.toml");
        let text = std::fs::read_to_string(file).unwrap();
        Config::from_toml_str(&text).unwrap().markers.unwrap()
    }

    fn is_found(line: &str, markers: &MarkerGroups) -> bool {
        let source = Source {
            groups: vec![0],
            path: "a/src/test/kotlin/ATest.kt".into(),
            readings: vec![format!("{line}\n")],
        };
        !skip_markers(&source, markers).is_empty()
    }

    fn is_skipped(line: &str) -> bool {
        is_found(line, &markers())
    }

    #[test]
    fn ac_081_skipped_and_focused_tests_are_found() {
        // The functions of the spec styles of Kotest 6.3.
        let x = "And Context Given Then When and context describe expect feature given it \
                 scenario should test then when";
        let f = "Context Given When context describe expect feature given it scenario should \
                 test when";
        for (letter, names) in [("x", x), ("f", f)] {
            for name in names.split_whitespace() {
                let line = format!("    {letter}{name}(\"a name\") {{");
                assert!(is_skipped(&line), "{line}");
            }
        }
        for line in [
            r#"    test("!a name") {"#,
            r#"    test("f:a name") {"#,
            r#"    "!a name" {"#,
            r#"    "f:a name" - {"#,
            r#"    "a name" xshould {"#,
            r#"    test("a name").config(enabled = false) {"#,
            r#"    "a name".config(enabledIf = { isLinux }) {"#,
            "        enabledOrReasonIf =",
            "@Ignored",
            "@Ignore",
            "@io.kotest.core.annotation.Ignored",
            "@file:Ignore",
            "@EnabledIf(OnlyOnLinux::class)",
            "@RequiresTag(\"slow\")",
            "@RequiresPlatform(Platform.JVM)",
            "@DoNotDiscover",
            "    @Disabled(\"later\") @Test",
            "    @org.junit.jupiter.api.Disabled",
            "    @DisabledOnOs(OS.WINDOWS)",
            "    @EnabledIfEnvironmentVariable(named = \"A\", matches = \"b\")",
            "        assumeTrue(isLinux)",
            "        assumingThat(isLinux) {",
            "        throw TestAbortedException()",
        ] {
            assert!(is_skipped(line), "{line}");
        }
    }

    #[test]
    fn ac_081_ordinary_tests_are_left_alone() {
        for line in [
            r#"    test("a name") {"#,
            r#"    "a name" {"#,
            r#"    "a name" should {"#,
            r#"    test("the lines fit on a page, xit") {"#,
            r#"        greeting shouldEndWith("!")"#,
            r#"        assertTrue(greeting.endsWith("!"))"#,
            "        if (user.enabled == true) {",
            "        val fit = context.width",
            "        user.isEnabled shouldBe true",
            "    @Test",
            "    @DisplayName(\"disabled users cannot sign in\")",
            "    @EnumSource(Color::class)",
            "        val assumed = true",
        ] {
            assert!(!is_skipped(line), "{line}");
        }
    }

    #[test]
    fn ac_082_assertions_are_found() {
        let mut markers = markers();
        // Both kinds of pattern look at one line in the same way.
        markers.groups[0].skip = markers.groups[0].assertion.clone();
        let asserts = |line: &str| is_found(line, &markers);
        for line in [
            r#"greet("Ada") shouldBe "Hello, Ada!""#,
            "shouldThrow<IllegalArgumentException> { greet(\"\") }",
            "list.shouldBeEmpty()",
            "list shouldNotContain 3",
            "assertTrue(isOpen)",
            "assertEquals(1, one)",
            "assertThrows<IllegalStateException> { open() }",
            "assertSoftly(user) {",
            "assert(isOpen)",
            "assertThat(user).isNotNull()",
            "fail(\"not reached\")",
        ] {
            assert!(asserts(line), "{line}");
        }
        for line in [
            r#"should("greet by name") {"#,
            r#""a name" should {"#,
            "greet(\"Ada\")",
            "val asserted = 1",
        ] {
            assert!(!asserts(line), "{line}");
        }
    }
}
