//! Text from tools and from the change itself, made safe to show.

use std::sync::LazyLock;

use regex::Regex;

/// Moves the cursor or reorders the line instead of being seen.
pub fn is_hidden(c: char) -> bool {
    let reorders = matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}'
    ) || matches!(c, '\u{2066}'..='\u{2069}');
    c.is_control() || reorders || matches!(c, '\u{2028}' | '\u{2029}')
}

/// Colors and the like: ESC, `[`, parameters, and one letter.
static CONTROL_SEQUENCES: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]").unwrap());

/// The output of a tool as plain lines. A progress bar that is drawn over
/// itself becomes one line for each time.
pub fn plain(text: &str) -> String {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.replace('\t', "    ");
    let mut text = CONTROL_SEQUENCES.replace_all(&text, "").into_owned();
    text.retain(|c| c == '\n' || !is_hidden(c));
    text
}

/// Nothing to read, whatever is in it. The schemas say the same.
pub fn is_blank(text: &str) -> bool {
    text.chars().all(|c| c.is_whitespace() || c == '\u{feff}')
}

/// `text` with every hidden character written out, such as `\\n`.
pub fn visible(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_hidden(c) {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

/// The text of a source file, as an editor shows it.
pub fn decode(bytes: &[u8]) -> String {
    let units = |bytes: &[u8], read: fn([u8; 2]) -> u16| {
        let (pairs, _) = bytes.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().map(|pair| read(*pair)).collect();
        // UTF-32 has the same mark, and more zeros.
        String::from_utf16_lossy(&units).replace('\0', "")
    };
    match bytes {
        [0xff, 0xfe, rest @ ..] => units(rest, u16::from_le_bytes),
        [0xfe, 0xff, rest @ ..] => units(rest, u16::from_be_bytes),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

/// Every way to read a source file, the literal one first. Nothing in a file
/// proves how the tools that run it read it: one mark or zero in the right
/// place would hide the rest from whoever settles for a single way.
pub fn readings(bytes: &[u8]) -> Vec<String> {
    let mut found = vec![String::from_utf8_lossy(bytes).into_owned()];
    if matches!(bytes, [0xff, 0xfe, ..] | [0xfe, 0xff, ..]) {
        found.push(decode(bytes));
    } else if bytes.contains(&0) {
        // UTF-16 without a mark. ASCII in it is found all the same.
        found.push(found[0].replace('\0', ""));
    }
    found
}

/// A version of rein for people: the commit that it is built from goes into
/// brackets.
pub fn shown_version(version: &str) -> String {
    match version.split_once('+') {
        Some((version, commit)) => format!("{version} ({commit})"),
        None => version.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_files_are_decoded() {
        let text = "// 잠금 ĀȀ\r\n@Skip x\n";
        let units: Vec<u16> = text.encode_utf16().collect();
        let little: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
        let big: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
        assert_eq!(decode(text.as_bytes()), text);
        assert_eq!(decode(&[b"\xff\xfe", &*little].concat()), text);
        assert_eq!(decode(&[b"\xfe\xff", &*big].concat()), text);
        assert_eq!(decode(b""), "");
        assert_eq!(decode(b"a\xffb"), "a\u{fffd}b");
    }

    #[test]
    fn the_literal_reading_is_always_there() {
        let ascii: Vec<u8> = "@Skip\n"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        assert_eq!(readings(&ascii)[1], "@Skip\n");
        assert_eq!(readings(&[b"\xff\xfe", &*ascii].concat())[1], "@Skip\n");
        assert_eq!(readings(b""), [""]);
        assert_eq!(readings("잠금".as_bytes()), ["잠금"]);
        assert_eq!(readings(b"/\0/ x"), ["/\0/ x", "// x"]);
        let hidden = readings(b"\xff\xfe@Skip");
        assert!(hidden[0].ends_with("@Skip"), "{hidden:?}");
    }

    #[test]
    fn hidden_characters_are_written_out() {
        assert_eq!(visible("a\nb\u{1b}[2J"), r"a\nb\u{1b}[2J");
        assert_eq!(visible("a\u{202e}b\u{2028}"), r"a\u{202e}b\u{2028}");
        assert_eq!(visible(r"잠금 \d+ 'x' 🙂"), r"잠금 \d+ 'x' 🙂");
    }
}
