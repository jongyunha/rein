//! Choosing the language for human output: `--lang` > `REIN_LANG` >
//! `rein.toml lang` > OS locale > English.

use std::ffi::OsString;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    En,
    Ko,
}

impl Lang {
    pub fn tag(self) -> &'static str {
        match self {
            Lang::En => "en",
            Lang::Ko => "ko",
        }
    }

    fn from_language(language: &str) -> Option<Lang> {
        match language {
            "en" => Some(Lang::En),
            "ko" => Some(Lang::Ko),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LangChoice {
    pub lang: Lang,
    /// The unsupported value that was explicitly requested, if any.
    pub warning: Option<String>,
}

/// Explicit sources (flag, env, config) warn when unsupported; the OS locale
/// falls back to English silently.
pub fn resolve_lang(
    cli: Option<&str>,
    rein_lang_env: Option<&str>,
    config_lang: Option<&str>,
    os_locale: Option<&str>,
) -> LangChoice {
    for explicit in [cli, rein_lang_env, config_lang].into_iter().flatten() {
        let raw = explicit.trim();
        if raw.is_empty() {
            continue;
        }
        return match parse_locale(raw).as_deref().and_then(Lang::from_language) {
            Some(lang) => LangChoice {
                lang,
                warning: None,
            },
            None => LangChoice {
                lang: Lang::En,
                warning: Some(raw.to_string()),
            },
        };
    }
    let lang = os_locale
        .and_then(parse_locale)
        .as_deref()
        .and_then(Lang::from_language)
        .unwrap_or(Lang::En);
    LangChoice {
        lang,
        warning: None,
    }
}

/// The value of `--lang`, also where the rest of the call is wrong.
pub fn asked_for(args: &[OsString]) -> Option<String> {
    let words: Vec<_> = args.iter().map(|arg| arg.to_string_lossy()).collect();
    let end = words.iter().position(|word| word == "--");
    let words = &words[..end.unwrap_or(words.len())];
    let next = |at: usize| words.get(at + 1).map(|value| value.to_string());
    let mut found = words.iter().enumerate().filter_map(|(at, word)| {
        if word == "--lang" {
            next(at)
        } else {
            word.strip_prefix("--lang=").map(str::to_string)
        }
    });
    found.next()
}

/// `language[_territory][.codeset][@modifier]` (or a BCP 47 tag) → the
/// lowercase language. `""`, `C`, `C.*` and `POSIX` give `None`.
pub fn parse_locale(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let base = raw.split('@').next().unwrap_or("");
    let base = base.split('.').next().unwrap_or("");
    if base.is_empty() || base == "C" || base == "POSIX" {
        return None;
    }
    let language = base.split(['_', '-']).next().unwrap_or("");
    if language.is_empty() {
        None
    } else {
        Some(language.to_ascii_lowercase())
    }
}

#[cfg(unix)]
pub fn os_locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|name| std::env::var(name).ok())
        .find(|v| !v.trim().is_empty())
}

#[cfg(not(unix))]
pub fn os_locale() -> Option<String> {
    sys_locale::get_locale()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn precedence_is_cli_env_config_os() {
        assert_eq!(
            resolve_lang(Some("ko"), Some("en"), Some("en"), Some("en")).lang,
            Lang::Ko
        );
        assert_eq!(
            resolve_lang(None, Some("ko"), Some("en"), None).lang,
            Lang::Ko
        );
        assert_eq!(
            resolve_lang(None, None, Some("ko"), Some("en")).lang,
            Lang::Ko
        );
        assert_eq!(resolve_lang(None, None, None, Some("ko")).lang, Lang::Ko);
        assert_eq!(resolve_lang(None, None, None, None).lang, Lang::En);
    }

    #[test]
    fn unsupported_explicit_language_warns_and_falls_back() {
        let c = resolve_lang(Some("ja"), None, None, None);
        assert_eq!((c.lang, c.warning.as_deref()), (Lang::En, Some("ja")));
        assert_eq!(resolve_lang(None, None, None, Some("fr")).warning, None);
    }

    #[test]
    fn parses_posix_locales() {
        assert_eq!(parse_locale("ko_KR.UTF-8").as_deref(), Some("ko"));
        assert_eq!(parse_locale("en_US@euro").as_deref(), Some("en"));
        assert_eq!(parse_locale("KO").as_deref(), Some("ko"));
        for silent in ["", "C", "C.UTF-8", "POSIX"] {
            assert_eq!(parse_locale(silent), None);
        }
    }
}
