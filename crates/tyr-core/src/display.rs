//! Field names and fixed values in plain words (ADR 0037).
//!
//! Reading views show a field name such as `latency_ms`, `latencyMs` or `latency-ms` as
//! "Latency ms", and, when the model asks, an enum or bool value such as `in_review` as
//! "In review". Only what is shown changes: files, JSON, MCP results, queries and what
//! `tyr set` takes keep the names and values as written. Pure and without allocation when
//! nothing changes; tyr-core's views call [`styled`] through the model
//! ([`crate::model::Model::field_name`], [`crate::model::Model::value_shown`]).

use std::borrow::Cow;

/// How names or values read: the model's `display:` styles.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Case {
    /// "Latency ms": the first word capitalised, the others lower case.
    #[default]
    Sentence,
    /// "Latency Ms": every word capitalised.
    Title,
    /// "latency ms".
    Lower,
    /// As written.
    Off,
}

impl Case {
    /// The words the model takes, in the order its messages name them.
    pub const NAMES: [&'static str; 4] = ["sentence", "title", "lower", "off"];

    pub fn parse(s: &str) -> Option<Case> {
        Some(match s {
            "sentence" => Case::Sentence,
            "title" => Case::Title,
            "lower" => Case::Lower,
            "off" => Case::Off,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Case::Sentence => "sentence",
            Case::Title => "title",
            Case::Lower => "lower",
            Case::Off => "off",
        }
    }
}

/// The model's `display:` block: how field names and the values of enum and bool fields
/// read in tyr's views.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Display {
    /// Field names (default: sentence case).
    pub names: Case,
    /// Enum and bool values, unless their field type says otherwise (default: as written).
    pub values: Case,
    /// Words spelled as given wherever they appear in a name or value (`ASIL`, `EU`),
    /// beside the built-in [`WORDS`].
    pub words: Vec<String>,
}

impl Default for Display {
    fn default() -> Self {
        Display {
            names: Case::Sentence,
            values: Case::Off,
            words: Vec::new(),
        }
    }
}

/// Words every project spells so: `doc_id` reads "Doc ID".
pub const WORDS: [&str; 2] = ["ID", "URL"];

/// The words of `s` when it is written as an identifier (`snake_case`, `kebab-case`,
/// `camelCase`, `PascalCase`, `SCREAMING_CASE`); `None` when it reads as it is: it holds a
/// space or another character (`brake pedal`, `B(D)`), is one all-caps word or digits
/// (`QM`, `ISO26262`, `1`), only separators, or is one of tyr's own names (`tyr-…`).
pub fn words_of(s: &str) -> Option<Vec<&str>> {
    if s.starts_with("tyr-")
        || !s
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return None;
    }
    let parts: Vec<&str> = s.split(['_', '-']).filter(|p| !p.is_empty()).collect();
    match parts.as_slice() {
        [] => return None,
        [one] if !one.chars().any(char::is_lowercase) => return None,
        _ => {}
    }
    let mut words = Vec::new();
    for p in parts {
        // At a change of case: `inReview` → in|Review, `HTTPResponse` → HTTP|Response;
        // digits stay with the word before them (`req2`, `ISO26262`).
        let chars: Vec<(usize, char)> = p.char_indices().collect();
        let mut start = 0;
        for i in 1..chars.len() {
            let (at, c) = chars[i];
            let prev = chars[i - 1].1;
            let next_lower = chars.get(i + 1).is_some_and(|(_, n)| n.is_lowercase());
            let split = c.is_uppercase()
                && (prev.is_lowercase()
                    || prev.is_numeric()
                    || (prev.is_uppercase() && next_lower));
            if split {
                words.push(&p[start..at]);
                start = at;
            }
        }
        words.push(&p[start..]);
    }
    Some(words)
}

/// `s` as `case` reads it (see the module): split by [`words_of`], each word in the case's
/// style, joined by spaces. A word in `words` (or [`WORDS`]), matched in any case, takes its
/// spelling; in input holding lower-case letters an all-caps word of two letters or more
/// keeps its case (`parseHTTPResponse` → "Parse HTTP response"); a single letter after the
/// first word is upper case except in `lower` (`asil_b` → "Asil B").
pub fn styled<'a>(s: &'a str, case: Case, words: &[String]) -> Cow<'a, str> {
    if case == Case::Off {
        return Cow::Borrowed(s);
    }
    let Some(parts) = words_of(s) else {
        return Cow::Borrowed(s);
    };
    // All capitals in several words (`SNAKE_CASE`) read as lower case.
    let mixed = s.chars().any(char::is_lowercase);
    let mut out = String::with_capacity(s.len() + parts.len());
    for (i, w) in parts.iter().enumerate() {
        if i > 0 {
            out.push(' ');
        }
        if let Some(spelt) = spelling(w, words) {
            out.push_str(spelt);
            continue;
        }
        let letters = w.chars().filter(|c| c.is_alphabetic()).count();
        if mixed && letters >= 2 && !w.chars().any(char::is_lowercase) {
            out.push_str(w);
            continue;
        }
        let single = letters == 1 && w.chars().count() == 1;
        let capital = match case {
            Case::Lower => false,
            Case::Title => true,
            Case::Sentence => i == 0 || single,
            Case::Off => unreachable!("returned above"),
        };
        let mut chars = w.chars();
        if capital {
            out.extend(chars.next().into_iter().flat_map(char::to_uppercase));
        }
        out.extend(chars.flat_map(char::to_lowercase));
    }
    if out == s {
        Cow::Borrowed(s)
    } else {
        Cow::Owned(out)
    }
}

/// A fixed value `v` (one, or a multiple field's list) as views show it: each by its label,
/// else in `case`, joined as [`crate::graph::value_text`] joins them.
pub fn value_shown(
    v: &serde_json::Value,
    case: Case,
    labels: &std::collections::BTreeMap<String, String>,
    words: &[String],
) -> String {
    let one = |v: &serde_json::Value| -> String {
        let text = crate::graph::value_text(v);
        match labels.get(&text) {
            Some(l) => l.clone(),
            None => styled(&text, case, words).into_owned(),
        }
    };
    match v {
        serde_json::Value::Array(a) => a.iter().map(one).collect::<Vec<_>>().join(", "),
        v => one(v),
    }
}

/// How a field reads, as [`ModelDisplay`] keeps it.
#[derive(Debug, Clone, Default, PartialEq)]
struct FieldDisplay {
    label: Option<String>,
    /// Enum or bool: its values are fixed.
    fixed: bool,
    case: Option<Case>,
    labels: std::collections::BTreeMap<String, String>,
}

/// A model's names and fixed values as views show them, read from the model's JSON
/// (`tyr model --format json`): what a front end without the model itself (the web UI)
/// needs to call [`styled`] as [`crate::model::Model::field_name`] and
/// [`crate::model::Model::value_shown`] do.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ModelDisplay {
    pub display: Display,
    /// By item type ([`crate::model::DOC_TYPE`] for documents), then by field, in model
    /// order.
    types: Vec<(String, Vec<(String, FieldDisplay)>)>,
}

impl ModelDisplay {
    /// From the model's JSON; a key it lacks keeps its default.
    pub fn from_model_json(m: &serde_json::Value) -> ModelDisplay {
        let mut display = Display::default();
        let d = &m["display"];
        if let Some(c) = d["names"].as_str().and_then(Case::parse) {
            display.names = c;
        }
        if let Some(c) = d["values"].as_str().and_then(Case::parse) {
            display.values = c;
        }
        display.words = (d["words"].as_array().into_iter().flatten())
            .filter_map(|w| w.as_str().map(str::to_string))
            .collect();
        let fields = |t: &serde_json::Value| -> Vec<(String, FieldDisplay)> {
            (t["fields"].as_array().into_iter().flatten())
                .filter_map(|f| {
                    let name = f["name"].as_str()?.to_string();
                    let labels = (f["labels"].as_object().into_iter().flatten())
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                        .collect();
                    Some((
                        name,
                        FieldDisplay {
                            label: f["label"].as_str().map(str::to_string),
                            fixed: matches!(f["type"].as_str(), Some("enum" | "bool")),
                            case: f["display"].as_str().and_then(Case::parse),
                            labels,
                        },
                    ))
                })
                .collect::<Vec<_>>()
        };
        // As the model's check does: names that would read alike keep their written ones.
        let fields = |t: &serde_json::Value| {
            let mut fs = fields(t);
            let shown: Vec<(String, String)> = (fs.iter())
                .map(|(n, f)| {
                    let s = match &f.label {
                        Some(l) => l.clone(),
                        None => styled(n, display.names, &display.words).into_owned(),
                    };
                    (n.clone(), s)
                })
                .collect();
            for i in tied(&shown) {
                if fs[i].1.label.is_none() {
                    fs[i].1.label = Some(fs[i].0.clone());
                }
            }
            fs
        };
        let mut types: Vec<(String, Vec<(String, FieldDisplay)>)> =
            (m["items"].as_array().into_iter().flatten())
                .filter_map(|t| Some((t["name"].as_str()?.to_string(), fields(t))))
                .collect();
        types.push((crate::model::DOC_TYPE.to_string(), fields(&m["documents"])));
        ModelDisplay { display, types }
    }

    fn field(&self, item_type: &str, name: &str) -> Option<&FieldDisplay> {
        let (_, fields) = self.types.iter().find(|(t, _)| t == item_type)?;
        fields.iter().find(|(n, _)| n == name).map(|(_, f)| f)
    }

    /// The `label` of `item_type`'s field `name`, or its name where names would tie.
    pub fn label_of(&self, item_type: &str, name: &str) -> Option<&str> {
        self.field(item_type, name)?.label.as_deref()
    }

    /// How the values of `item_type`'s field `name` read, when they are fixed: their
    /// style and their labels.
    pub fn values_of(
        &self,
        item_type: &str,
        name: &str,
    ) -> Option<(Case, &std::collections::BTreeMap<String, String>)> {
        let f = self.field(item_type, name).filter(|f| f.fixed)?;
        Some((f.case.unwrap_or(self.display.values), &f.labels))
    }

    /// The name of `item_type`'s field (or of a built-in property) as views show it.
    pub fn name<'a>(&self, item_type: &str, name: &'a str) -> Cow<'a, str> {
        match self.field(item_type, name).and_then(|f| f.label.clone()) {
            Some(l) => Cow::Owned(l),
            None => styled(name, self.display.names, &self.display.words),
        }
    }

    /// A table column's or a search column's heading: the label of the first item type's
    /// field of that name, else the name styled.
    pub fn column<'a>(&self, name: &'a str) -> Cow<'a, str> {
        let label = (self.types.iter())
            .flat_map(|(_, f)| f)
            .find(|(n, _)| n == name)
            .and_then(|(_, f)| f.label.clone());
        match label {
            Some(l) => Cow::Owned(l),
            None => styled(name, self.display.names, &self.display.words),
        }
    }

    /// The value `v` of `item_type`'s field `name` as views show it, when that differs
    /// from [`crate::graph::value_text`]'s; `None` for a value that reads as written.
    pub fn value(&self, item_type: &str, name: &str, v: &serde_json::Value) -> Option<String> {
        let f = self.field(item_type, name).filter(|f| f.fixed)?;
        let case = f.case.unwrap_or(self.display.values);
        if case == Case::Off && f.labels.is_empty() {
            return None;
        }
        let shown = value_shown(v, case, &f.labels, &self.display.words);
        (shown != crate::graph::value_text(v)).then_some(shown)
    }
}

/// The spelling `words` (or [`WORDS`]) gives `w`, compared in any case.
fn spelling<'w>(w: &str, words: &'w [String]) -> Option<&'w str> {
    let same = |x: &str| {
        x.chars()
            .flat_map(char::to_lowercase)
            .eq(w.chars().flat_map(char::to_lowercase))
    };
    words
        .iter()
        .map(String::as_str)
        .find(|x| same(x))
        .or_else(|| WORDS.iter().copied().find(|x| same(x)))
}

/// Whether `shown` differs from `written` in more than letter case (`Latency ms` from
/// `latency_ms`, not `Status` from `status`): where a view explains the model, it then
/// names the written beside it.
pub fn reads_apart(written: &str, shown: &str) -> bool {
    !written
        .chars()
        .flat_map(char::to_lowercase)
        .eq(shown.chars().flat_map(char::to_lowercase))
}

/// `a` or `an` before a name that a model gives, by its first letters: `an implements link`,
/// `an upstream link`, `a unittest`.
pub fn article(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let you = ["uni", "use", "usa", "usu", "uti"];
    let vowel =
        name.starts_with(['a', 'e', 'i', 'o', 'u']) && !you.iter().any(|y| name.starts_with(y));
    if vowel { "an" } else { "a" }
}

/// Whether `w` may be a `words` entry: one word, letters and digits only.
pub fn is_word(w: &str) -> bool {
    !w.is_empty() && w.chars().all(char::is_alphanumeric)
}

/// The first two of `shown` (stored text, text shown) that read the same, if any: a
/// picker could not tell them apart.
pub fn tie(shown: &[(String, String)]) -> Option<(&str, &str, &str)> {
    for (i, (a, sa)) in shown.iter().enumerate() {
        if let Some((b, _)) = shown[i + 1..].iter().find(|(_, sb)| sb == sa) {
            return Some((a, b, sa));
        }
    }
    None
}

/// The places of every entry of `shown` whose text another entry also reads.
pub fn tied(shown: &[(String, String)]) -> Vec<usize> {
    (0..shown.len())
        .filter(|&i| (shown.iter().enumerate()).any(|(j, (_, s))| j != i && *s == shown[i].1))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(s: &str, words: &[&str]) -> [String; 4] {
        let w: Vec<String> = words.iter().map(|x| x.to_string()).collect();
        [Case::Sentence, Case::Title, Case::Lower, Case::Off].map(|c| styled(s, c, &w).into_owned())
    }

    /// <tyr-item id="5b8e2f71-4c3a-4d6e-9a1f-7c2b8e4d6a13" type="unittest">
    /// Names written in snake, kebab, camel, Pascal and screaming case read as words in
    /// sentence, title and lower case; acronyms, the model's words and single letters keep
    /// their capitals, digits stay with their word, and text already readable is left as
    /// written.
    /// <tyr-link type="verifies" target="72be5814-008c-410d-bce5-68c6f35706cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_read_as_words() {
        let cases: [(&str, &[&str], [&str; 3]); 14] = [
            (
                "latency_ms",
                &[],
                ["Latency ms", "Latency Ms", "latency ms"],
            ),
            ("inReview", &[], ["In review", "In Review", "in review"]),
            ("InReview", &[], ["In review", "In Review", "in review"]),
            ("in-review", &[], ["In review", "In Review", "in review"]),
            (
                "SNAKE_CASE",
                &[],
                ["Snake case", "Snake Case", "snake case"],
            ),
            (
                "parseHTTPResponse",
                &[],
                [
                    "Parse HTTP response",
                    "Parse HTTP Response",
                    "parse HTTP response",
                ],
            ),
            ("sw_req2", &[], ["Sw req2", "Sw Req2", "sw req2"]),
            ("asil_b", &[], ["Asil B", "Asil B", "asil b"]),
            ("asil_b", &["ASIL"], ["ASIL B", "ASIL B", "ASIL b"]),
            ("eu", &["EU"], ["EU", "EU", "EU"]),
            ("eu", &[], ["Eu", "Eu", "eu"]),
            ("__x_axis__", &[], ["X axis", "X Axis", "x axis"]),
            ("doc_id", &[], ["Doc ID", "Doc ID", "doc ID"]),
            (
                "Ångström_värde",
                &[],
                ["Ångström värde", "Ångström Värde", "ångström värde"],
            ),
        ];
        for (s, words, want) in cases {
            let got = all(s, words);
            assert_eq!(got[..3], want, "{s}");
            assert_eq!(got[3], s, "{s}: off");
        }
        for s in [
            "QM",
            "ISO26262",
            "B(D)",
            "brake pedal",
            "1",
            "__",
            "a.b",
            "tyr-layout",
            "",
        ] {
            assert_eq!(all(s, &[]), [s; 4].map(String::from), "{s}");
            assert!(matches!(styled(s, Case::Sentence, &[]), Cow::Borrowed(_)));
        }
        // Today's table headings for snake and one-word names stay as they were.
        for s in ["key", "title", "status", "linked_from", "latency_ms"] {
            let old = {
                let mut c = s.replace('_', " ");
                c.replace_range(..1, &c[..1].to_uppercase());
                c
            };
            assert_eq!(styled(s, Case::Sentence, &[]), old);
        }
        assert!(matches!(
            styled("draft", Case::Lower, &[]),
            Cow::Borrowed(_)
        ));
    }

    /// <tyr-item id="9c4d1e6b-2a7f-4b3c-8e5d-1f6a9b2c7d40" type="unittest">
    /// Two values or names that read the same are found as a tie; a `words` entry is one
    /// word of letters and digits.
    /// <tyr-link type="verifies" target="72be5814-008c-410d-bce5-68c6f35706cb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn ties_and_words() {
        let shown = |v: &[&str]| -> Vec<(String, String)> {
            v.iter()
                .map(|s| (s.to_string(), styled(s, Case::Sentence, &[]).into_owned()))
                .collect()
        };
        assert_eq!(
            tie(&shown(&["draft", "in_review", "inReview"])),
            Some(("in_review", "inReview", "In review"))
        );
        assert_eq!(tie(&shown(&["draft", "in_review"])), None);
        assert!(is_word("ASIL") && is_word("ISO26262"));
        assert!(reads_apart("latency_ms", "Latency ms") && reads_apart("inReview", "In review"));
        assert!(!reads_apart("status", "Status") && !reads_apart("asil", "ASIL"));
        assert!(!is_word("") && !is_word("two words") && !is_word("a_b") && !is_word("a-b"));
        assert_eq!(Case::parse("title"), Some(Case::Title));
        assert_eq!(Case::parse("upper"), None);
    }
}
