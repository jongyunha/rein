//! `rein rules`.

use std::path::Path;

use rein_core::outcome::{Finding, Outcome};
use rein_core::repo_rules::{RepoRule, RuleCheck, rules_in_force};
use rein_core::rules::{self, RuleDef};
use serde_json::{Value, json};

use crate::catalog::Catalog;
use crate::cli::{Format, TOOL_ERROR};
use crate::contract_cmd::finish;
use crate::render::{params, render_error, render_rule, render_rules};

enum Rule<'a> {
    Core(&'static RuleDef),
    Own(&'a RepoRule),
}

/// Lists every rule, or explains the one called `id`.
pub(crate) fn rules(id: Option<&str>, format: Format, cat: &Catalog) -> i32 {
    // An ID of rein needs no repository, and none that is in order.
    let core = id.and_then(rules::find);
    let (own, problem) = match core {
        Some(_) => (vec![], None),
        None => rules_in_force(Path::new(".")),
    };
    if let Some(problem) = &problem {
        eprint!("{}", render_error(problem, cat));
    }
    let wanted = |rule: &Rule| id.is_none_or(|id| rule.id().eq_ignore_ascii_case(id));
    let all = rules::ALL.iter().map(|rule| Rule::Core(rule));
    let all = all.chain(own.iter().map(Rule::Own));
    let found: Vec<Rule> = all.filter(wanted).collect();
    if let (Some(id), true) = (id, found.is_empty()) {
        let finding = Finding::new(&rules::ARG_CONTRACT, "arg-unknown-rule").param("rule", id);
        return finish(Err(render_error(&finding, cat)));
    }
    let code = finish(Ok(match (format, id) {
        (Format::Json, _) => {
            let found: Vec<Value> = found.iter().map(Rule::to_json).collect();
            format!("{:#}\n", json!({ "rules": found }))
        }
        (Format::Human, None) => {
            let rows: Vec<[String; 3]> = found
                .iter()
                .map(|r| [r.id().to_string(), r.effect_text(cat), r.title(cat)])
                .collect();
            render_rules(&rows)
        }
        (Format::Human, Some(_)) => found.iter().map(|r| r.explain(cat)).collect(),
    }));
    // The list lacks the rules of the repository.
    if problem.is_some() { TOOL_ERROR } else { code }
}

impl Rule<'_> {
    fn id(&self) -> &str {
        match self {
            Rule::Core(rule) => rule.id,
            Rule::Own(rule) => &rule.id,
        }
    }

    fn effect(&self) -> Outcome {
        match self {
            Rule::Core(rule) => rule.effect,
            Rule::Own(rule) if rule.check == RuleCheck::ReviewOnly => Outcome::Pass,
            Rule::Own(_) => Outcome::Violation,
        }
    }

    fn effect_text(&self, cat: &Catalog) -> String {
        let key = format!("effect-{}", self.effect().exit_code());
        cat.render(&key, &params(&[]))
    }

    fn title(&self, cat: &Catalog) -> String {
        match self {
            Rule::Core(rule) => cat.render(&rule.text_key("title"), &params(&[])),
            Rule::Own(rule) => rule.title.clone(),
        }
    }

    fn explain(&self, cat: &Catalog) -> String {
        let line = |key: &str, name: &str, text: &str| cat.render(key, &params(&[(name, text)]));
        let core = |rule: &RuleDef, part: &str| cat.render(&rule.text_key(part), &params(&[]));
        let (why, fix) = match self {
            Rule::Core(rule) => (core(rule, "why"), core(rule, "fix")),
            Rule::Own(rule) => (rule.why.clone(), rule.fix.clone()),
        };
        let mut lines = vec![
            line("rules-effect", "effect", &self.effect_text(cat)),
            line("rules-why", "text", &why),
            line("rules-fix", "text", &fix),
        ];
        if let Rule::Own(rule) = self {
            lines.push(match &rule.check {
                RuleCheck::Check(check) => line("rules-check", "check", check),
                RuleCheck::ReviewOnly => cat.render("rules-review-only", &params(&[])),
            });
            let docs = rule.docs.iter();
            lines.extend(docs.map(|docs| line("rules-docs", "docs", docs)));
        }
        render_rule(self.id(), &self.title(cat), &lines)
    }

    /// The same in every language: of a core rule only what never changes.
    fn to_json(&self) -> Value {
        match self {
            Rule::Core(rule) => json!({
                "id": rule.id,
                "effect": rule.effect,
                "source": "core",
                "message_keys": rule.message_keys,
            }),
            Rule::Own(rule) => json!({
                "id": rule.id,
                "effect": self.effect(),
                "source": "repository",
                "title": rule.title,
                "why": rule.why,
                "fix": rule.fix,
                "check": match &rule.check {
                    RuleCheck::Check(check) => Some(check),
                    RuleCheck::ReviewOnly => None,
                },
                "docs": rule.docs,
                "line": rule.line,
            }),
        }
    }
}
