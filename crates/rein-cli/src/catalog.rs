//! Fluent message catalogs (en, ko), embedded in the binary.

use std::collections::{BTreeMap, BTreeSet};

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use fluent_syntax::ast;
use unic_langid::LanguageIdentifier;

use crate::lang::Lang;

/// The messages, the explanations of the core rules, and the help.
const EN_SOURCES: [&str; 3] = [
    include_str!("../../../i18n/en/rein.ftl"),
    include_str!("../../../i18n/en/rules.ftl"),
    include_str!("../../../i18n/en/cli.ftl"),
];
const KO_SOURCES: [&str; 3] = [
    include_str!("../../../i18n/ko/rein.ftl"),
    include_str!("../../../i18n/ko/rules.ftl"),
    include_str!("../../../i18n/ko/cli.ftl"),
];

pub fn catalog_sources(lang: Lang) -> [&'static str; 3] {
    match lang {
        Lang::En => EN_SOURCES,
        Lang::Ko => KO_SOURCES,
    }
}

pub struct Catalog {
    lang: Lang,
    bundle: FluentBundle<FluentResource>,
}

impl Catalog {
    pub fn new(lang: Lang) -> Catalog {
        let id: LanguageIdentifier = lang.tag().parse().expect("valid language tag");
        let mut bundle = FluentBundle::new_concurrent(vec![id]);
        // Invisible bidi marks around variables break copied paths.
        bundle.set_use_isolating(false);
        for source in catalog_sources(lang) {
            let resource =
                FluentResource::try_new(source.to_string()).expect("embedded catalog parses");
            bundle
                .add_resource(resource)
                .expect("embedded catalogs have no duplicate keys");
        }
        Catalog { lang, bundle }
    }

    pub fn lang(&self) -> Lang {
        self.lang
    }

    /// Renders `key`; a missing key falls back to `key k=v, ...`.
    pub fn render(&self, key: &str, params: &BTreeMap<String, String>) -> String {
        self.try_render(key, params)
            .unwrap_or_else(|_| fallback(key, params))
    }

    pub fn try_render(
        &self,
        key: &str,
        params: &BTreeMap<String, String>,
    ) -> Result<String, String> {
        let message = self
            .bundle
            .get_message(key)
            .ok_or_else(|| format!("missing key {key}"))?;
        let pattern = message
            .value()
            .ok_or_else(|| format!("key {key} has no value"))?;
        let mut args = FluentArgs::new();
        for (name, value) in params {
            // Numbers select plural forms; "007" is text and stays as it is.
            match value.parse::<i64>() {
                Ok(n) if n.to_string() == *value => {
                    args.set(name.clone(), FluentValue::from(n));
                }
                _ => args.set(name.clone(), FluentValue::from(value.clone())),
            }
        }
        let mut errors = Vec::new();
        let text = self
            .bundle
            .format_pattern(pattern, Some(&args), &mut errors)
            .into_owned();
        if errors.is_empty() {
            Ok(text)
        } else {
            Err(format!("{errors:?}"))
        }
    }
}

fn fallback(key: &str, params: &BTreeMap<String, String>) -> String {
    if params.is_empty() {
        return key.to_string();
    }
    let pairs: Vec<String> = params.iter().map(|(k, v)| format!("{k}={v}")).collect();
    format!("{key} {}", pairs.join(", "))
}

fn messages(lang: Lang) -> Vec<ast::Message<&'static str>> {
    let sources = catalog_sources(lang).into_iter();
    let parsed = sources.map(|s| fluent_syntax::parser::parse(s).expect("embedded catalog parses"));
    parsed
        .flat_map(|resource| resource.body)
        .filter_map(|entry| match entry {
            ast::Entry::Message(m) => Some(m),
            _ => None,
        })
        .collect()
}

pub fn catalog_keys(lang: Lang) -> BTreeSet<String> {
    messages(lang)
        .into_iter()
        .map(|m| m.id.name.to_string())
        .collect()
}

pub fn catalog_variables(lang: Lang, key: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    if let Some(pattern) = messages(lang)
        .into_iter()
        .find(|m| m.id.name == key)
        .and_then(|m| m.value)
    {
        collect_pattern(&pattern, &mut out);
    }
    out
}

fn collect_pattern(pattern: &ast::Pattern<&str>, out: &mut BTreeSet<String>) {
    for element in &pattern.elements {
        if let ast::PatternElement::Placeable { expression } = element {
            collect_expression(expression, out);
        }
    }
}

fn collect_expression(expression: &ast::Expression<&str>, out: &mut BTreeSet<String>) {
    match expression {
        ast::Expression::Inline(inline) => collect_inline(inline, out),
        ast::Expression::Select { selector, variants } => {
            collect_inline(selector, out);
            for variant in variants {
                collect_pattern(&variant.value, out);
            }
        }
    }
}

fn collect_inline(inline: &ast::InlineExpression<&str>, out: &mut BTreeSet<String>) {
    match inline {
        ast::InlineExpression::VariableReference { id } => {
            out.insert(id.name.to_string());
        }
        ast::InlineExpression::Placeable { expression } => collect_expression(expression, out),
        ast::InlineExpression::FunctionReference { arguments, .. } => {
            for arg in &arguments.positional {
                collect_inline(arg, out);
            }
            for named in &arguments.named {
                collect_inline(&named.value, out);
            }
        }
        _ => {}
    }
}
