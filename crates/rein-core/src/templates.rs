//! The files that `rein init` leaves for agents and people to read.

/// Anything but Korean is English.
fn pick(lang: &str, en: &'static str, ko: &'static str) -> &'static str {
    if lang == "ko" { ko } else { en }
}

/// `AGENTS.md`: what an agent does with a verdict.
pub fn agents(lang: &str) -> &'static str {
    pick(
        lang,
        include_str!("../../../templates/en/AGENTS.md"),
        include_str!("../../../templates/ko/AGENTS.md"),
    )
}

/// `TRUST.md`: what a verdict does not promise.
pub fn trust(lang: &str) -> &'static str {
    pick(
        lang,
        include_str!("../../../templates/en/TRUST.md"),
        include_str!("../../../templates/ko/TRUST.md"),
    )
}

/// The workflow that judges pull requests on GitHub, with the action of this
/// version.
pub fn github_workflow(version: &semver::Version) -> String {
    include_str!("../../../templates/github/rein.yml").replace("{version}", &version.to_string())
}

/// The ruleset for GitHub that ties a merge to the workflow above.
pub fn github_ruleset(needs_owner_review: bool) -> String {
    let text = include_str!("../../../templates/github/ruleset.json").to_string();
    if needs_owner_review {
        return text;
    }
    let reviews = [
        ("required_approving_review_count", "1", "0"),
        ("require_code_owner_review", "true", "false"),
        ("dismiss_stale_reviews_on_push", "true", "false"),
        ("require_last_push_approval", "true", "false"),
    ];
    reviews.iter().fold(text, |text, (key, on, off)| {
        text.replace(&format!("\"{key}\": {on}"), &format!("\"{key}\": {off}"))
    })
}

/// The part of `AGENTS.md` that is the same in every repository, for one
/// that has its own file already.
pub fn agents_rules(lang: &str) -> &'static str {
    let text = agents(lang);
    text.find("\n## ").map_or(text, |at| &text[at + 1..])
}
