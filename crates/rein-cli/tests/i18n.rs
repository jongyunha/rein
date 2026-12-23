use std::collections::BTreeMap;

use rein_cli::catalog::{Catalog, catalog_keys, catalog_sources, catalog_variables};
use rein_cli::lang::Lang;

fn sample_params(lang: Lang, key: &str) -> BTreeMap<String, String> {
    catalog_variables(lang, key)
        .into_iter()
        .map(|v| (v, "x".to_string()))
        .collect()
}

#[test]
fn catalogs_have_same_keys() {
    assert_eq!(catalog_keys(Lang::En), catalog_keys(Lang::Ko));
}

#[test]
fn catalogs_have_same_variables() {
    for key in catalog_keys(Lang::En) {
        assert_eq!(
            catalog_variables(Lang::En, &key),
            catalog_variables(Lang::Ko, &key),
            "variables differ for {key}"
        );
    }
}

#[test]
fn every_message_renders_in_both_languages() {
    for lang in [Lang::En, Lang::Ko] {
        let cat = Catalog::new(lang);
        for key in catalog_keys(lang) {
            let params = sample_params(lang, &key);
            if let Err(e) = cat.try_render(&key, &params) {
                panic!("{}/{key}: {e}", lang.tag());
            }
        }
    }
}

#[test]
fn every_core_message_key_is_in_catalog() {
    let keys = catalog_keys(Lang::En);
    for key in rein_core::rules::all_message_keys() {
        assert!(keys.contains(key), "missing catalog key {key}");
    }
}

#[test]
fn korean_has_no_particle_after_variable() {
    let re =
        regex::Regex::new(r"\{\s*\$\w+\s*\}(을|를|이|가|은|는|에|의|로|으로|와|과|도|만)").unwrap();
    let sources = catalog_sources(Lang::Ko);
    let hits = sources.iter().flat_map(|s| re.find_iter(s));
    let hits: Vec<&str> = hits.map(|m| m.as_str()).collect();
    assert!(hits.is_empty(), "particle after variable: {hits:?}");
}

#[test]
fn rendered_text_has_no_bidi_isolation_marks() {
    let cat = Catalog::new(Lang::En);
    let params = BTreeMap::from([
        ("check".to_string(), "api:test".to_string()),
        ("program".to_string(), "/a b/c".to_string()),
    ]);
    let text = cat.render("run-program-not-found", &params);
    assert!(
        !text.contains('\u{2068}') && !text.contains('\u{2069}'),
        "{text:?}"
    );
    assert!(text.contains("/a b/c"), "{text}");
}

#[test]
fn missing_key_falls_back_to_key_and_params() {
    let cat = Catalog::new(Lang::Ko);
    let params = BTreeMap::from([("a".to_string(), "1".to_string())]);
    assert_eq!(cat.render("no-such-key", &params), "no-such-key a=1");
}

#[test]
fn number_like_text_is_shown_unchanged() {
    let cat = Catalog::new(Lang::En);
    for name in ["007", "0278159", "+5", "-0", "7", "1000000"] {
        let params = [("check", "c"), ("suite", "s"), ("name", name)];
        let params = params.map(|(k, v)| (k.to_string(), v.to_string())).into();
        let text = cat.render("test-failed", &params);
        assert!(text.ends_with(&format!(":: {name}")), "{text}");
    }
    let count = |n: &str| cat.render("tests-count", &[("count".into(), n.into())].into());
    assert_eq!(
        (count("1"), count("2")),
        ("1 test".into(), "2 tests".into())
    );
}

mod rules {
    use std::collections::BTreeSet;

    use super::*;
    use rein_core::outcome::Outcome;
    use rein_core::rules::{ALL, CFG_RULES, find};

    #[test]
    fn ac_042_every_core_rule_is_explained() {
        let parts = ["title", "why", "fix"];
        let keys = ALL.iter().flat_map(|r| parts.map(|part| r.text_key(part)));
        let expected: BTreeSet<String> = keys.collect();
        for lang in [Lang::En, Lang::Ko] {
            let cat = Catalog::new(lang);
            for rule in ALL {
                for part in parts {
                    let key = rule.text_key(part);
                    let text = cat.try_render(&key, &BTreeMap::new());
                    let text = text.unwrap_or_else(|e| panic!("{}/{key}: {e}", lang.tag()));
                    assert!(!text.trim().is_empty(), "{}/{key}", lang.tag());
                    assert!(!text.contains('\n'), "{}/{key}", lang.tag());
                    let is_short = text.chars().count() <= 80;
                    assert!(part != "title" || is_short, "{}/{key}: {text}", lang.tag());
                }
            }
            // An explanation without a rule is left over from something.
            let keys = catalog_keys(lang).into_iter();
            let found: BTreeSet<String> = keys.filter(|k| k.starts_with("rule-")).collect();
            assert_eq!(found, expected);
        }
    }

    /// Next to code, an edit of the policy is a second reason to be blocked,
    /// and the base still judges.
    #[test]
    fn advice_to_edit_the_policy_says_where() {
        let policy = ["rein.toml", "CODEOWNERS", "`assertion`", "`covers`"];
        for (lang, apart) in [(Lang::En, "pull request"), (Lang::Ko, "PR")] {
            let cat = Catalog::new(lang);
            // No other change is judged by rules.md.
            let blocking = ALL.iter().filter(|r| r.effect != Outcome::Pass);
            for rule in blocking.filter(|r| r.id != CFG_RULES.id) {
                let fix = cat.render(&rule.text_key("fix"), &BTreeMap::new());
                let is_named = policy.iter().any(|name| fix.contains(name));
                assert!(!is_named || fix.contains(apart), "{}: {fix}", rule.id);
            }
            let covers = cat.render("con-uncovered", &sample_params(lang, "con-uncovered"));
            assert!(covers.contains(apart), "{covers}");
        }
    }

    #[test]
    fn rules_are_found_by_their_id() {
        assert_eq!(find("CORE-TEST-003").map(|r| r.id), Some("CORE-TEST-003"));
        assert_eq!(find("core-test-003").map(|r| r.id), Some("CORE-TEST-003"));
        assert_eq!(find("CORE-TEST-03"), None);
        let key = find("CORE-TEST-003").unwrap().text_key("why");
        assert_eq!(key, "rule-core-test-003-why");
    }
}
