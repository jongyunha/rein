//! Hides secrets before anything is recorded: declared environment values
//! and common token shapes. A safety net, not a secret scanner.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::outcome::{Detail, Finding};
use crate::text::visible;

const MASK: &str = "[REDACTED]";
const MIN_SECRET_CHARS: usize = 4;
const MAX_LINE_CHARS: usize = 160;

static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"ghp_[A-Za-z0-9]{36}",
        r"|gh[osru]_[A-Za-z0-9]{36}",
        r"|github_pat_[A-Za-z0-9_]{20,}",
        r"|xox[abprs]-[A-Za-z0-9-]{10,}",
        r"|AKIA[0-9A-Z]{16}",
        // The boundary keeps words like "task-..." readable.
        r"|\bsk-[A-Za-z0-9_-]{20,}",
        r"|-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
    ))
    .unwrap()
});

pub struct Redactor {
    /// Longest first, so a value that contains another is masked whole.
    values: Vec<String>,
}

impl Redactor {
    /// Values shorter than four characters are dropped: masking them would
    /// shred ordinary text.
    pub fn new(secret_values: Vec<String>) -> Redactor {
        let mut values = secret_values;
        // Test IDs have such characters written out.
        let written_out: Vec<String> = values.iter().map(|v| visible(v)).collect();
        values.extend(written_out);
        values.retain(|v| v.chars().count() >= MIN_SECRET_CHARS);
        values.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        values.dedup();
        Redactor { values }
    }

    pub fn redact(&self, s: &str) -> String {
        let mut out = s.to_string();
        for value in &self.values {
            out = out.replace(value, MASK);
        }
        TOKENS.replace_all(&out, MASK).into_owned()
    }

    /// For a line that people only need to recognize. Cut first, the rest of
    /// a secret might not be known as one.
    pub fn redact_line(&self, line: &str) -> String {
        let line = self.redact(line);
        match line.char_indices().nth(MAX_LINE_CHARS) {
            Some((end, _)) => format!("{}…", &line[..end]),
            None => line,
        }
    }

    pub fn redact_finding(&self, finding: &mut Finding) {
        for value in finding.params.values_mut() {
            *value = self.redact(value);
        }
        for value in finding.detail.iter_mut().flat_map(Detail::values_mut) {
            *value = self.redact(value);
        }
        if let Some(raw) = &mut finding.raw_message {
            *raw = self.redact(raw);
        }
        for end in &mut finding.output {
            end.log = self.redact(&end.log);
            end.text = self.redact(&end.text);
        }
    }

    /// Rewrites the file only when something was masked. Bytes that are not
    /// UTF-8 are then replaced lossily.
    pub fn redact_file(&self, path: &Path) -> std::io::Result<()> {
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let masked = self.redact(&text);
        if masked != text {
            std::fs::write(path, masked)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_env_values_and_token_patterns() {
        let r = Redactor::new(vec!["hunter22".into(), "hunter22-long".into()]);
        assert_eq!(r.redact("pw=hunter22;"), "pw=[REDACTED];");
        // The longer value wins, so no tail of it is left behind.
        assert_eq!(r.redact("hunter22-long"), "[REDACTED]");
        let tokens = [
            format!("ghp_{}", "a".repeat(36)),
            format!("ghs_{}", "B".repeat(36)),
            format!("github_pat_{}", "a1_".repeat(8)),
            format!("xoxb-{}", "1".repeat(12)),
            format!("AKIA{}", "A1".repeat(8)),
            format!("sk-{}", "k".repeat(24)),
            "-----BEGIN RSA PRIVATE KEY-----\nabc\n-----END RSA PRIVATE KEY-----".to_string(),
        ];
        for t in tokens {
            assert_eq!(r.redact(&format!("a {t} b")), "a [REDACTED] b", "{t}");
        }
        assert_eq!(r.redact("nothing here"), "nothing here");
    }

    #[test]
    fn ignores_short_env_values() {
        let r = Redactor::new(vec!["abc".into(), String::new()]);
        assert_eq!(r.redact("abc"), "abc");
    }

    /// Test IDs are written with their hidden characters spelled out.
    #[test]
    fn a_secret_is_found_with_its_newline_written_out() {
        let redactor = Redactor::new(vec!["first\nsecond".into()]);
        assert_eq!(redactor.redact(r"s :: first\nsecond"), "s :: [REDACTED]");
    }
}
