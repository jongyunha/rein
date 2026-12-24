//! `.rein/baseline/escapes.json`: the suppressed lint results and the skip
//! markers that were accepted. Each is known by its file, its rule and the
//! text of its line, so that it survives edits around it.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::baseline::{SEPARATOR, unique_checks};
use crate::outcome::{Detail, foreign, why, wrong_format};
use crate::text::visible;

pub const ESCAPE_BASELINE_FILE: &str = ".rein/baseline/escapes.json";
const FORMAT: &str = "rein-escape-baseline";
const VERSION: u32 = 1;
const HASH_LENGTH: usize = 12;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EscapeBaseline {
    /// Suppressed results by check.
    pub checks: BTreeMap<String, BTreeSet<String>>,
    /// Skip markers in the source. `None`: never measured.
    pub markers: Option<BTreeSet<String>>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: String,
    version: u32,
    #[serde(deserialize_with = "unique_checks")]
    checks: BTreeMap<String, BTreeSet<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    markers: Option<BTreeSet<String>>,
}

/// One suppressed result or marker as it was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    pub path: String,
    pub rule: String,
    pub line_text: String,
    /// Not part of what it is known by.
    pub line: Option<u32>,
}

/// Every escape that is there now is in exactly one of these.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Compared {
    pub new: BTreeSet<String>,
    /// Same file and rule as an accepted one that is gone, but another line.
    pub edited: BTreeSet<String>,
    pub accepted: BTreeSet<String>,
}

impl EscapeBaseline {
    pub fn parse(bytes: &[u8]) -> Result<EscapeBaseline, Detail> {
        let file: File = serde_json::from_slice(bytes).map_err(foreign)?;
        if file.format != FORMAT || file.version != VERSION {
            return Err(wrong_format(
                (FORMAT, VERSION),
                (&file.format, file.version),
            ));
        }
        let ids = file.checks.values().chain(&file.markers).flatten();
        if let Some(id) = ids.into_iter().find(|id| !is_escape_id(id)) {
            return Err(why("why-not-an-escape").with("escape", id));
        }
        Ok(EscapeBaseline {
            checks: file.checks,
            markers: file.markers,
        })
    }

    /// One escape per line, sorted, so that diffs and merges stay readable.
    pub fn to_bytes(&self) -> Vec<u8> {
        let file = File {
            format: FORMAT.to_string(),
            version: VERSION,
            checks: self.checks.clone(),
            markers: self.markers.clone(),
        };
        let mut bytes = serde_json::to_vec_pretty(&file).expect("strings serialize");
        bytes.push(b'\n');
        bytes
    }
}

/// `<path> :: <rule> <hash>`, taken apart.
struct Parts<'a> {
    path: &'a str,
    rule: &'a str,
    /// Without the number that tells equal lines apart.
    hash: &'a str,
}

fn parts(id: &str) -> Option<Parts<'_>> {
    let (place, hash) = id.rsplit_once(' ')?;
    let (path, rule) = place.rsplit_once(SEPARATOR)?;
    let (hash, number) = hash.split_once('#').unwrap_or((hash, "2"));
    let is_hash =
        hash.len() == HASH_LENGTH && hash.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    let is_number = number
        .parse::<usize>()
        .is_ok_and(|n| n > 1 && n.to_string() == number);
    (is_hash && is_number).then_some(Parts { path, rule, hash })
}

/// Whether `id` looks like what [`escape_ids`] makes.
pub(crate) fn is_escape_id(id: &str) -> bool {
    parts(id).is_some()
}

/// A stable ID for each.
pub fn escape_ids(found: &[Occurrence]) -> BTreeSet<String> {
    by_id(found).into_keys().collect()
}

/// Each under its ID. Equal ones are numbered from the second on.
pub(crate) fn by_id(found: &[Occurrence]) -> BTreeMap<String, &Occurrence> {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    let ids = found.iter().map(|o| {
        let words: Vec<&str> = o.line_text.split_whitespace().collect();
        let hash = hex::encode(Sha256::digest(words.join(" ")));
        let place = visible(&format!("{}{SEPARATOR}{}", o.path, o.rule));
        let id = format!("{place} {}", &hash[..HASH_LENGTH]);
        let count = seen.entry(id.clone()).or_default();
        *count += 1;
        let id = match count {
            1 => id,
            n => format!("{id}#{n}"),
        };
        (id, o)
    });
    ids.collect()
}

/// Whether an accepted one that is gone and one that came belong together.
type Pairs<'a> = dyn Fn(&Parts, &Parts) -> bool + 'a;

/// Pairs what is there `now` with what was accepted: first the same IDs, then
/// the same line in another file, then another line of the same file. The
/// last two may hide a swap, so both count as edited.
pub fn compare_escapes(old: &BTreeSet<String>, now: &BTreeSet<String>) -> Compared {
    let mut found = Compared {
        accepted: now.intersection(old).cloned().collect(),
        ..Compared::default()
    };
    let mut gone: Vec<Parts> = old.difference(now).filter_map(|id| parts(id)).collect();
    let mut left: Vec<(&String, Option<Parts>)> =
        now.difference(old).map(|id| (id, parts(id))).collect();
    let still: BTreeSet<(String, String)> = left
        .iter()
        .filter_map(|(_, p)| p.as_ref())
        .map(|p| (p.path.to_string(), p.rule.to_string()))
        .collect();
    let same_line = |g: &Parts, p: &Parts| g.rule == p.rule && g.hash == p.hash;
    // One of a file that still has another to pair is taken last.
    let steps: [&Pairs; 4] = [
        &|g, p| same_line(g, p) && g.path == p.path,
        &|g, p| same_line(g, p) && !still.contains(&(g.path.to_string(), g.rule.to_string())),
        &|g, p| g.rule == p.rule && g.path == p.path,
        &|g, p| same_line(g, p),
    ];
    for (step, matches) in steps.into_iter().enumerate() {
        left.retain(|(id, p)| {
            let Some(p) = p else { return true };
            let Some(at) = gone.iter().position(|g| matches(g, p)) else {
                return true;
            };
            gone.remove(at);
            let paired = if step == 0 {
                &mut found.accepted
            } else {
                &mut found.edited
            };
            paired.insert(id.to_string());
            false
        });
    }
    found.new = left.into_iter().map(|(id, _)| id.clone()).collect();
    found
}

/// What the baseline becomes, and what it refuses: it never accepts more.
/// Without an earlier entry it takes everything.
pub fn lowered(
    old: Option<&BTreeSet<String>>,
    now: &BTreeSet<String>,
) -> (BTreeSet<String>, BTreeSet<String>) {
    let Some(old) = old else {
        return (now.clone(), BTreeSet::new());
    };
    let mut found = compare_escapes(old, now);
    found.accepted.append(&mut found.edited);
    (found.accepted, found.new)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(path: &str, rule: &str, line: &str) -> Occurrence {
        Occurrence {
            path: path.into(),
            rule: rule.into(),
            line_text: line.into(),
            line: None,
        }
    }

    fn compare(old: &[Occurrence], now: &[Occurrence]) -> [usize; 3] {
        let found = compare_escapes(&escape_ids(old), &escape_ids(now));
        [found.new.len(), found.edited.len(), found.accepted.len()]
    }

    #[test]
    fn ids_name_the_place() {
        let two = vec![at("src/a b.py", "RUFF-E501", " x = 1 "); 2];
        let ids: Vec<String> = escape_ids(&two).into_iter().collect();
        assert_eq!(ids.len(), 2);
        assert!(ids[0].starts_with("src/a b.py :: RUFF-E501 "), "{ids:?}");
        assert_eq!(ids[1], format!("{}#2", ids[0]));
        assert_eq!(ids[0].len(), "src/a b.py :: RUFF-E501 ".len() + 12);
        let hidden = escape_ids(&[at("a\nb", "R\u{202e}", "")]);
        assert!(hidden.first().unwrap().starts_with(r"a\nb :: R\u{202e} "));
    }

    #[test]
    fn only_ids_as_rein_writes_them_count() {
        assert!(is_escape_id("a :: R 0123456789ab#2"));
        for id in [
            "a :: R 0123456789AB",
            "a :: R 0123456789ab#+2",
            "a :: R 0123456789ab#02",
        ] {
            assert!(!is_escape_id(id), "{id}");
        }
    }

    #[test]
    fn moving_or_shifting_is_not_new() {
        let old = [at("a.py", "R", "x = 1  # noqa"), at("a.py", "R", "y")];
        // The same lines in another order and with another indentation.
        let shifted = [at("a.py", "R", "y"), at("a.py", "R", "\tx  = 1 # noqa\r")];
        assert_eq!(compare(&old, &shifted), [0, 0, 2]);
        let moved = [at("lib/b.py", "R", "x = 1 # noqa"), at("a.py", "R", "y")];
        assert_eq!(compare(&old, &moved), [0, 1, 1]);
        assert_eq!(compare(&old, &[]), [0, 0, 0]);
    }

    #[test]
    fn editing_the_line_is_reported_not_new() {
        let old = [at("a.py", "R", "x = 1")];
        assert_eq!(compare(&old, &[at("a.py", "R", "x = 2")]), [0, 1, 0]);
        // Only as many as are gone.
        let two = [at("a.py", "R", "x = 2"), at("a.py", "R", "x = 3")];
        assert_eq!(compare(&old, &two), [1, 1, 0]);
        let beside = [at("a.py", "R", "x = 1"), at("a.py", "R", "x = 3")];
        assert_eq!(compare(&old, &beside), [1, 0, 1]);
    }

    /// The same line in another file may be a move or a swap: a person has to
    /// see it.
    #[test]
    fn a_move_to_another_file_is_reported() {
        let id = |path: &str, line: &str| {
            let one = Occurrence {
                path: path.to_string(),
                rule: "R".to_string(),
                line_text: line.to_string(),
                line: None,
            };
            escape_ids(&[one]).into_iter().next().unwrap()
        };
        let set = |ids: &[String]| ids.iter().cloned().collect::<BTreeSet<String>>();
        let found = compare_escapes(&set(&[id("a", "h")]), &set(&[id("z", "h")]));
        assert_eq!(found.edited, set(&[id("z", "h")]));
        assert_eq!((found.accepted, found.new), (set(&[]), set(&[])));

        // `b` became `c`, and the line in `a` was edited: neither is new.
        let old = set(&[id("a", "h"), id("b", "h")]);
        let now = set(&[id("c", "h"), id("a", "k")]);
        let found = compare_escapes(&old, &now);
        assert_eq!(found.edited, now);
        assert_eq!(found.new, set(&[]));
    }

    #[test]
    fn one_out_one_in_elsewhere_is_new() {
        let old = [at("a.py", "R", "x = 1")];
        assert_eq!(compare(&old, &[at("b.py", "R", "y = 1")]), [1, 0, 0]);
        assert_eq!(compare(&old, &[at("a.py", "S", "x = 1")]), [1, 0, 0]);
    }

    #[test]
    fn equal_lines_are_counted() {
        let line = at("a.py", "R", "x = 1");
        let times = |n: usize| vec![line.clone(); n];
        assert_eq!(compare(&times(2), &times(3)), [1, 0, 2]);
        assert_eq!(compare(&times(3), &times(2)), [0, 0, 2]);
        // A copy elsewhere is not a move.
        let copied = [line.clone(), at("b.py", "R", "x = 1")];
        assert_eq!(compare(&times(1), &copied), [1, 0, 1]);
    }

    #[test]
    fn lowering_never_adds() {
        let old = escape_ids(&[at("a", "R", "1"), at("a", "R", "2"), at("b", "R", "3")]);
        let now = escape_ids(&[at("a", "R", "1"), at("c", "R", "4")]);
        let (kept, refused) = lowered(Some(&old), &now);
        assert_eq!(kept, escape_ids(&[at("a", "R", "1")]));
        assert_eq!(refused, escape_ids(&[at("c", "R", "4")]));
        // Whoever starts to measure takes things as they are.
        assert_eq!(lowered(None, &now), (now.clone(), BTreeSet::new()));
        let (kept, refused) = lowered(Some(&BTreeSet::new()), &now);
        assert_eq!((kept, refused), (BTreeSet::new(), now));
    }

    #[test]
    fn a_broken_file_is_an_error() {
        let ids = escape_ids(&[at("a.py", "R", "x")]);
        let mut whole = EscapeBaseline::default();
        for markers in [None, Some(BTreeSet::new()), Some(ids.clone())] {
            whole.markers = markers;
            assert_eq!(EscapeBaseline::parse(&whole.to_bytes()).unwrap(), whole);
        }
        whole.checks.insert("lint".into(), ids);
        assert_eq!(EscapeBaseline::parse(&whole.to_bytes()).unwrap(), whole);
        let text = String::from_utf8(whole.to_bytes()).unwrap();
        let head = r#"{"format": "rein-escape-baseline", "version": 1, "#;
        for broken in [
            text.replace(FORMAT, "rein-test-baseline"),
            text.replace("\"version\": 1", "\"version\": 2"),
            text.replace("\"markers\"", "\"marks\""),
            text[..text.len() / 2].to_string(),
            format!(r#"{head}"checks": {{"a": [], "a": []}}}}"#),
            format!(r#"{head}"checks": {{"a": ["src/a.py"]}}}}"#),
            format!(r#"{head}"checks": {{}}, "markers": ["a.py :: skip xyz"]}}"#),
            format!("{head}\"markers\": []}}"),
        ] {
            assert!(
                EscapeBaseline::parse(broken.as_bytes()).is_err(),
                "{broken}"
            );
        }
    }
}
