//! Autolinks (ADR 0031): a mention of another tool's item, such as `BUG-42`, shown as a
//! link to it. The model's `autolinks:` holds the rules: a regular expression and the
//! address a match links to. Front ends show the links where they render text for reading;
//! nothing here writes to a file, and the text as written stays what every other reader
//! (files, JSON, MCP, diffs, fingerprints, `check`) sees.
//!
//! The engine has no I/O and compiles to wasm32: the web UI runs it on the rules the
//! model's JSON gives.

use std::borrow::Cow;
use std::ops::Range;

use regex::{Regex, RegexBuilder, RegexSet};
use serde::{Deserialize, Serialize};

/// The largest compiled program a rule's expression may take, so that a model cannot make
/// every view slow. The `regex` crate matches in linear time.
const SIZE_LIMIT: usize = 1 << 20;

/// A rule as the model writes it, under `autolinks:`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
#[schemars(rename = "Autolink")]
pub struct Spec {
    /// The rule's name, by which an item type's or a field's `autolinks:` list names it.
    pub name: String,
    /// A regular expression (Rust syntax) for the text that becomes a link, such as
    /// `BUG-(\d+)`. A match that starts or ends inside a word (a hyphen between letters
    /// or digits joins one: `12-BUG-3` holds no `BUG-3`) is left as it is, as is an
    /// item's key, unique value or id, or a part of the run of letters, digits, `-` and
    /// `_` that is one.
    #[serde(rename = "match")]
    pub pattern: String,
    /// The address a match links to: `https://` or `http://` and the host written out, then
    /// the match's groups as `$1`, `${1}`, `$name` or `${name}` (`$0` is the whole match,
    /// `$$` a dollar). Group values are percent-encoded.
    pub url: String,
    /// The text the link shows, with the same `$` groups (not encoded). Default: the match.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// A part of a url or text template: written text, or a group of the match.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    Lit(String),
    Group(usize),
}

#[derive(Debug, Clone)]
struct Rule {
    spec: Spec,
    re: Regex,
    url: Vec<Piece>,
    text: Option<Vec<Piece>>,
}

/// The model's rules, compiled once when it is read.
#[derive(Debug, Clone, Default)]
pub struct Autolinks {
    rules: Vec<Rule>,
    /// Every rule's expression, for a first pass that tells which rules match at all.
    any: Option<RegexSet>,
}

/// Which rules apply to a text: every one in the model's order, or exactly these (indices
/// into the rules), in this order of precedence. `Only(&[])` is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which<'a> {
    All,
    Only(&'a [usize]),
}

impl Which<'_> {
    /// No rule applies.
    pub const NONE: Which<'static> = Which::Only(&[]);
}

/// A match that becomes a link: where it is in the text, the rule's index, the text the
/// link shows and its address.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Found {
    pub range: Range<usize>,
    pub rule: usize,
    pub text: String,
    pub url: String,
}

impl Autolinks {
    /// Compile the model's rules; every problem is reported, one message each, naming the
    /// rule.
    pub fn compile(specs: Vec<Spec>) -> Result<Autolinks, Vec<String>> {
        let mut errors = Vec::new();
        let mut rules: Vec<Rule> = Vec::new();
        for spec in specs {
            let what = format!("autolinks '{}'", spec.name);
            let valid_name = spec
                .name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
                && (spec.name.chars()).all(|c| c.is_ascii_alphanumeric() || "_-.".contains(c));
            if !valid_name {
                errors.push(format!(
                    "{what}: not a valid name (a letter, then letters, digits, '_', '-', '.')"
                ));
                continue;
            }
            if rules.iter().any(|r| r.spec.name == spec.name) {
                errors.push(format!("{what}: defined twice"));
                continue;
            }
            match compile_rule(&spec) {
                Ok((re, url, text)) => rules.push(Rule {
                    spec,
                    re,
                    url,
                    text,
                }),
                Err(e) => errors.extend(e.into_iter().map(|e| format!("{what}: {e}"))),
            }
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let any = if rules.is_empty() {
            None
        } else {
            let set = regex::RegexSetBuilder::new(rules.iter().map(|r| r.spec.pattern.as_str()))
                .size_limit(SIZE_LIMIT * rules.len())
                .build()
                .map_err(|e| vec![format!("autolinks: {e}")])?;
            Some(set)
        };
        Ok(Autolinks { rules, any })
    }

    pub fn is_empty(&self) -> bool {
        self.rules.is_empty()
    }

    pub fn len(&self) -> usize {
        self.rules.len()
    }

    /// The rules as the model writes them, in its order.
    pub fn specs(&self) -> impl Iterator<Item = &Spec> {
        self.rules.iter().map(|r| &r.spec)
    }

    /// The index of the rule named `name`.
    pub fn index_of(&self, name: &str) -> Option<usize> {
        self.rules.iter().position(|r| r.spec.name == name)
    }

    /// The rule names a list gives, resolved to indices: an unknown name or one given twice
    /// is an error naming the rules there are.
    pub fn resolve(&self, names: &[String]) -> Result<Vec<usize>, String> {
        let mut out = Vec::new();
        for n in names {
            let Some(i) = self.index_of(n) else {
                let known: Vec<&str> = self.specs().map(|s| s.name.as_str()).collect();
                return Err(if known.is_empty() {
                    format!("no autolink named '{n}' (the model has no autolinks)")
                } else {
                    format!("no autolink named '{n}' (rules: {})", known.join(", "))
                });
            };
            if out.contains(&i) {
                return Err(format!("'{n}' is listed twice"));
            }
            out.push(i);
        }
        Ok(out)
    }

    /// The links in `text`: the matches of the rules `which` names, outside what is not
    /// prose (code, math, links, addresses, HTML, tyr's tags), in the order they stand. A
    /// match that starts or ends inside a word (a hyphen between letters or digits joins
    /// one), holds a line break or `|`, or that `is_key` says names an item tyr knows
    /// ([`names_an_item`]), it or the id-like token it lies in, is left out. Of
    /// overlapping matches the leftmost wins; at the same place, the rule `which` lists
    /// first.
    pub fn find(&self, text: &str, which: Which, is_key: &dyn Fn(&str) -> bool) -> Vec<Found> {
        let Some(any) = &self.any else {
            return Vec::new();
        };
        let order: Vec<usize> = match which {
            Which::All => (0..self.rules.len()).collect(),
            Which::Only(l) => l
                .iter()
                .copied()
                .filter(|&i| i < self.rules.len())
                .collect(),
        };
        if order.is_empty() {
            return Vec::new();
        }
        // One pass over the text tells which rules match at all: most texts mention nothing.
        let set = any.matches(text);
        let order: Vec<usize> = order.into_iter().filter(|&i| set.matched(i)).collect();
        if order.is_empty() {
            return Vec::new();
        }
        let blocked = not_linkable(text);
        // (start, precedence, found)
        let mut candidates: Vec<(usize, usize, Found)> = Vec::new();
        for (precedence, &r) in order.iter().enumerate() {
            let rule = &self.rules[r];
            let mut at = 0;
            while at <= text.len() {
                let c = rule.re.captures_at(text, at);
                #[cfg(test)]
                crate::growth::step_by(c.as_ref().map_or(text.len(), |c| c.get_match().end()) - at);
                let Some(c) = c else {
                    break;
                };
                let m = c.get(0).expect("whole match");
                let next = next_char(text, m.start());
                if let Err(resume) = acceptable(text, m.range(), &blocked, is_key) {
                    // A rejected match hides no other that could be accepted: the search
                    // goes on where one could start, never again over the same text.
                    at = resume.max(next);
                    continue;
                }
                let shown = match &rule.text {
                    Some(t) => expand(t, &c, false),
                    None => m.as_str().to_string(),
                };
                if shown.trim().is_empty() {
                    at = next;
                    continue;
                }
                candidates.push((
                    m.start(),
                    precedence,
                    Found {
                        range: m.range(),
                        rule: r,
                        text: shown,
                        url: expand(&rule.url, &c, true),
                    },
                ));
                at = m.end().max(next);
            }
        }
        crate::sort::by_key(&mut candidates, |(start, precedence, _)| {
            (*start, *precedence)
        });
        let mut out: Vec<Found> = Vec::new();
        for (_, _, f) in candidates {
            if out.last().is_none_or(|l| f.range.start >= l.range.end) {
                out.push(f);
            }
        }
        out
    }

    /// `text` with each link [`Autolinks::find`] finds written as a Markdown link,
    /// `[text](url)`, the text escaped; borrowed when there is none.
    pub fn apply<'a>(
        &self,
        text: &'a str,
        which: Which,
        is_key: &dyn Fn(&str) -> bool,
    ) -> Cow<'a, str> {
        let found = self.find(text, which, is_key);
        if found.is_empty() {
            return Cow::Borrowed(text);
        }
        let mut out = String::with_capacity(text.len() + found.len() * 40);
        let mut last = 0;
        for f in found {
            out.push_str(&text[last..f.range.start]);
            out.push('[');
            out.push_str(&escape_text(&f.text));
            out.push_str("](");
            out.push_str(&f.url);
            out.push(')');
            last = f.range.end;
        }
        out.push_str(&text[last..]);
        Cow::Owned(out)
    }
}

/// The autolinks of a model as its JSON gives them (`tyr model --format json`): the rules,
/// and which apply to each item type's text and fields. For a front end that has the
/// model's JSON, not the model (the web UI).
#[derive(Debug, Clone, Default)]
pub struct ModelLinks {
    pub rules: Autolinks,
    /// By item type: the rules its `autolinks:` names, if it names any.
    items: std::collections::HashMap<String, Option<Vec<usize>>>,
    /// By (item type, field), for fields of several lines: whether it is Markdown, and the
    /// rules it names.
    fields: std::collections::HashMap<(String, String), FieldLinks>,
}

/// A field's kind (whether it is Markdown) and the rules it names, if any.
type FieldLinks = (bool, Option<Vec<usize>>);

impl ModelLinks {
    /// Read from the model's JSON; `None` when it has no rules (or they do not compile).
    pub fn from_model_json(m: &serde_json::Value) -> Option<ModelLinks> {
        let specs: Vec<Spec> = serde_json::from_value(m.get("autolinks")?.clone()).ok()?;
        let rules = Autolinks::compile(specs).ok()?;
        if rules.is_empty() {
            return None;
        }
        let names = |v: &serde_json::Value| -> Option<Vec<usize>> {
            let list: Vec<String> = serde_json::from_value(v.get("autolinks")?.clone()).ok()?;
            rules.resolve(&list).ok()
        };
        let (mut items, mut fields) = (
            std::collections::HashMap::new(),
            std::collections::HashMap::new(),
        );
        for t in m["items"].as_array().into_iter().flatten() {
            let Some(ty) = t["name"].as_str() else {
                continue;
            };
            items.insert(ty.to_string(), names(t));
            for f in t["fields"].as_array().into_iter().flatten() {
                let (Some(name), Some(kind)) = (f["name"].as_str(), f["type"].as_str()) else {
                    continue;
                };
                if kind == "markdown" || kind == "text" {
                    fields.insert(
                        (ty.to_string(), name.to_string()),
                        (kind == "markdown", names(f)),
                    );
                }
            }
        }
        Some(ModelLinks {
            rules,
            items,
            fields,
        })
    }

    /// The rules that apply to the text of an item of type `ty`.
    pub fn for_item(&self, ty: &str) -> Which<'_> {
        match self.items.get(ty) {
            Some(Some(l)) => Which::Only(l),
            _ => Which::All,
        }
    }

    /// The rules that apply to field `field` of an item of type `ty`: those it names, else
    /// every rule on a `markdown` field and none on others.
    pub fn for_field(&self, ty: &str, field: &str) -> Which<'_> {
        match self.fields.get(&(ty.to_string(), field.to_string())) {
            Some((_, Some(l))) => Which::Only(l),
            Some((true, None)) => Which::All,
            _ => Which::NONE,
        }
    }
}

/// A project's item ids, sorted in their compact form (lowercase, no `-`), to tell
/// whether a match is an item's id or a unique prefix of one (a short id, ADR 0010)
/// with one binary search.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Ids(Vec<String>);

impl Ids {
    pub fn new<'a>(ids: impl IntoIterator<Item = &'a str>) -> Ids {
        let mut v: Vec<String> = ids.into_iter().map(compact_id).collect();
        v.sort_unstable();
        v.dedup();
        Ids(v)
    }

    /// Whether `s` is one of the ids, or a prefix of exactly one of at least 8 hex digits
    /// (any case), written without `-` or with them where an id has them, as `tyr`
    /// resolves a short id.
    pub fn names_one(&self, s: &str) -> bool {
        let in_place = |(i, c): (usize, char)| {
            c.is_ascii_hexdigit() || (c == '-' && matches!(i, 8 | 13 | 18 | 23))
        };
        if s.len() < 8 || !s.char_indices().all(in_place) {
            return false;
        }
        let q = compact_id(s);
        if q.len() < 8 {
            return false;
        }
        let at = self.0.partition_point(|id| id.as_str() < q.as_str());
        self.0.get(at).is_some_and(|id| id.starts_with(&q))
            && self.0.get(at + 1).is_none_or(|id| !id.starts_with(&q))
    }
}

fn compact_id(id: &str) -> String {
    id.chars()
        .filter(|&c| c != '-')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether `s` names an item tyr knows, the rule every front end asks before it links a
/// match (ADR 0031): a value of a unique field (`is_value`: a key and the like) or an
/// item's id or unique short id in one of `ids` (a project's each). [`Autolinks::find`]
/// asks it of the match and of the id-like token it lies in.
pub fn names_an_item<'a>(
    s: &str,
    is_value: impl Fn(&str) -> bool,
    ids: impl IntoIterator<Item = &'a Ids>,
) -> bool {
    is_value(s) || ids.into_iter().any(|i| i.names_one(s))
}

/// A rule's expression and templates, checked.
#[allow(clippy::type_complexity)]
fn compile_rule(spec: &Spec) -> Result<(Regex, Vec<Piece>, Option<Vec<Piece>>), Vec<String>> {
    let re = RegexBuilder::new(&spec.pattern)
        .size_limit(SIZE_LIMIT)
        .build()
        .map_err(|e| {
            // The crate's message spans lines (the expression and a caret); its last line
            // says what is wrong.
            let msg = e.to_string();
            let last = msg
                .lines()
                .rev()
                .find(|l| !l.trim().is_empty())
                .unwrap_or("");
            vec![format!(
                "match: '{}' is not a valid regular expression: {}",
                spec.pattern,
                last.trim().trim_start_matches("error: ")
            )]
        })?;
    let mut errors = Vec::new();
    if re.is_match("") {
        errors.push(format!(
            "match: '{}' matches empty text; it must match at least one character",
            spec.pattern
        ));
    }
    let url = match template(&spec.url, &re) {
        Ok(url) => {
            if let Err(e) = check_url(&url) {
                errors.push(format!("url: {e}"));
            }
            Some(url)
        }
        Err(e) => {
            errors.push(format!("url: {e}"));
            None
        }
    };
    let text = match spec.text.as_deref().map(|t| template(t, &re)).transpose() {
        Ok(t) => {
            if spec
                .text
                .as_deref()
                .is_some_and(|t| t.contains(['\n', '\r']))
            {
                errors.push("text: a link's text is one line".to_string());
            }
            t
        }
        Err(e) => {
            errors.push(format!("text: {e}"));
            None
        }
    };
    match url {
        Some(url) if errors.is_empty() => Ok((re, url, text)),
        _ => Err(errors),
    }
}

/// A template in the `regex` crate's syntax: `$1`, `${1}`, `$name`, `${name}`, `$$`; any
/// other `$` is itself.
fn template(src: &str, re: &Regex) -> Result<Vec<Piece>, String> {
    let mut out: Vec<Piece> = Vec::new();
    let mut lit = String::new();
    let mut rest = src;
    while let Some(p) = rest.find('$') {
        lit.push_str(&rest[..p]);
        let after = &rest[p + 1..];
        let (name, used, braced) = if let Some(b) = after.strip_prefix('{') {
            match b.find('}') {
                Some(e) => (&b[..e], e + 2, true),
                None => return Err(format!("'${{' without its '}}' in '{src}'")),
            }
        } else {
            let n = after
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
                .count();
            (&after[..n], n, false)
        };
        if let Some(r) = after.strip_prefix('$') {
            lit.push('$');
            rest = r;
            continue;
        }
        if name.is_empty() {
            if braced {
                return Err(format!("'${{}}' names no group in '{src}'"));
            }
            lit.push('$');
            rest = after;
            continue;
        }
        let digits = name.bytes().all(|b| b.is_ascii_digit());
        if !braced && !digits && name.as_bytes()[0].is_ascii_digit() {
            let n: String = name.chars().take_while(char::is_ascii_digit).collect();
            return Err(format!(
                "'${name}' names the group '{name}'; write '${{{n}}}{}' for group {n} followed by '{}'",
                &name[n.len()..],
                &name[n.len()..]
            ));
        }
        let group = if digits {
            name.parse::<usize>()
                .ok()
                .filter(|&i| i < re.captures_len())
        } else {
            re.capture_names().position(|n| n == Some(name))
        };
        let Some(group) = group else {
            return Err(format!(
                "'${name}' names no group of the match (it has {})",
                groups(re)
            ));
        };
        if !lit.is_empty() {
            out.push(Piece::Lit(std::mem::take(&mut lit)));
        }
        out.push(Piece::Group(group));
        rest = &after[used..];
    }
    lit.push_str(rest);
    if !lit.is_empty() {
        out.push(Piece::Lit(lit));
    }
    Ok(out)
}

/// The groups of an expression, for a message: `0, 1, 2 (id)`.
fn groups(re: &Regex) -> String {
    (re.capture_names().enumerate())
        .map(|(i, n)| match n {
            Some(n) => format!("{i} ({n})"),
            None => i.to_string(),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A url template must start with the scheme and host written out, and its written parts
/// must hold nothing that ends or breaks an address in Markdown or a terminal.
fn check_url(url: &[Piece]) -> Result<(), String> {
    let first = match url.first() {
        Some(Piece::Lit(l)) => l.as_str(),
        _ => "",
    };
    let Some(rest) = (first.strip_prefix("https://")).or_else(|| first.strip_prefix("http://"))
    else {
        return Err(
            "it must start with 'https://' or 'http://', written out (no other scheme)".into(),
        );
    };
    let host_end = rest.find(['/', '?', '#']);
    let host = &rest[..host_end.unwrap_or(rest.len())];
    if host.is_empty() {
        return Err("no host after '//'".into());
    }
    if host_end.is_none() && url.len() > 1 {
        return Err(format!(
            "the host must be written out: put '/' after '{host}', before the first group"
        ));
    }
    for p in url {
        if let Piece::Lit(l) = p
            && let Some(c) = l
                .chars()
                .find(|&c| c.is_whitespace() || c.is_control() || "<>()\"'`\\".contains(c))
        {
            return Err(format!(
                "{} cannot be in an address; write it percent-encoded ({})",
                match c {
                    ' ' => "a space".to_string(),
                    c if c.is_control() || c.is_whitespace() => {
                        format!("the character U+{:04X}", c as u32)
                    }
                    c => format!("'{c}'"),
                },
                percent_encode(&c.to_string())
            ));
        }
    }
    Ok(())
}

/// A template filled in from a match; groups percent-encoded for an address. A group that
/// took no part in the match is empty.
fn expand(t: &[Piece], c: &regex::Captures, encode: bool) -> String {
    let mut out = String::new();
    for p in t {
        match p {
            Piece::Lit(l) => out.push_str(l),
            Piece::Group(g) => {
                let v = c.get(*g).map_or("", |m| m.as_str());
                if encode {
                    out.push_str(&percent_encode(v));
                } else {
                    out.push_str(v);
                }
            }
        }
    }
    out
}

/// Every byte but ASCII letters, digits and `-._~` as `%XX`: a group's value cannot end the
/// address, add a part to it, or carry a control character to a terminal.
pub fn percent_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A link's text as a Markdown label: characters that would end it or start inline syntax
/// escaped.
fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if "\\[]*_`~<>&$|!".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

fn next_char(text: &str, at: usize) -> usize {
    text[at..]
        .chars()
        .next()
        .map_or(at + 1, |c| at + c.len_utf8())
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Whether `before` ends in a word: a letter or digit, or underscores after one
/// (`foo_BUG-1`), or a hyphen after one (`12-BUG-1`: a hyphen joins an id); underscores
/// alone are emphasis (`_BUG-1_`).
fn word_before(before: &str) -> bool {
    let b = before.trim_end_matches('_');
    let b = b.strip_suffix('-').unwrap_or(b);
    b.chars().next_back().is_some_and(char::is_alphanumeric)
}

/// Whether `after` starts with a word, as [`word_before`] says (`BUG-1-V2`).
fn word_after(after: &str) -> bool {
    let a = after.trim_start_matches('_');
    let a = a.strip_prefix('-').unwrap_or(a);
    a.chars().next().is_some_and(char::is_alphanumeric)
}

/// The id-like token a match lies in: the match widened over letters, digits, `-` and
/// `_` on both sides, less the `-` and `_` at its new ends (`SW-REF-24` around `REF-24`;
/// `BUG-1` in `(BUG-1-)`). It widens by at most [`TOKEN_REACH`] bytes a side, so that a
/// long run of such characters costs no more than that per match.
fn token_around(text: &str, r: &Range<usize>) -> Range<usize> {
    let joins = |c: char| c.is_alphanumeric() || c == '-' || c == '_';
    let mut start = r.start;
    for c in text[..r.start].chars().rev().take_while(|&c| joins(c)) {
        if r.start - start + c.len_utf8() > TOKEN_REACH {
            break;
        }
        start -= c.len_utf8();
    }
    let mut end = r.end;
    for c in text[r.end..].chars().take_while(|&c| joins(c)) {
        if end - r.end + c.len_utf8() > TOKEN_REACH {
            break;
        }
        end += c.len_utf8();
    }
    let lead = &text[start..r.start];
    start += lead.len() - lead.trim_start_matches(['-', '_']).len();
    let trail = &text[r.end..end];
    end -= trail.len() - trail.trim_end_matches(['-', '_']).len();
    start..end
}

/// How far [`token_around`] looks on each side of a match: longer than any key.
const TOKEN_REACH: usize = 128;

/// Whether a match may become a link; if not, `Err` with where the search may go on: past
/// the word it starts inside, or at the first byte it may not hold (a line break, `|`,
/// code and the like), so that rejected text is not searched again from each of its
/// characters (linear time for the usual rules; a match that ends inside a word resumes
/// one character on).
fn acceptable(
    text: &str,
    r: Range<usize>,
    blocked: &[bool],
    is_key: &dyn Fn(&str) -> bool,
) -> Result<(), usize> {
    let m = &text[r.clone()];
    let (Some(first), Some(last)) = (m.chars().next(), m.chars().next_back()) else {
        return Err(r.end);
    };
    // A word boundary where the match starts or ends with a word character, as GitHub's
    // autolinks: `XBUG-1` and `BUG-12x` are no `BUG-1` and `BUG-12`; a hyphen between
    // letters or digits joins an id, so neither are `12-BUG-1` and `BUG-1-V2`. Every
    // start inside the same word fails alike.
    if is_word(first) && word_before(&text[..r.start]) {
        let word = text[r.start..].find(|c| !is_word(c));
        return Err(word.map_or(text.len(), |w| r.start + w));
    }
    let bad = |i: usize, c: char| matches!(c, '\n' | '\r' | '|') || blocked[i];
    if let Some((i, _)) = m.char_indices().find(|&(i, c)| bad(r.start + i, c)) {
        // On past the run of such bytes: no match starting in it is accepted.
        let from = r.start + i;
        let past = text[from..]
            .char_indices()
            .find(|&(j, c)| !bad(from + j, c));
        return Err(past.map_or(text.len(), |(j, _)| from + j));
    }
    if is_word(last) && word_after(&text[r.end..]) {
        return Err(r.start);
    }
    // Never an item's name, nor a part of one: `SW-REF-24` holds no `REF-24`.
    let token = token_around(text, &r);
    if is_key(m) || (token != r && is_key(&text[token])) {
        return Err(r.start);
    }
    Ok(())
}

/// The bytes of `text` that are not prose a link may be made in: code (fenced, indented,
/// spans), math, links and their addresses, bare addresses, link reference definitions,
/// footnotes, HTML comments and tags, and tyr's reference, query, list and table tags
/// whole.
fn not_linkable(text: &str) -> Vec<bool> {
    static TAGS: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        let tag = |n: &str| {
            format!(r#"<tyr-{n}\b(?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>(?s:.*?)</tyr-{n}\s*>)"#)
        };
        Regex::new(&format!(
            r"(?s)<!--.*?-->|{}|{}|{}|{}|</?[A-Za-z][^<>\n]*>|\[\^[^\]\n]*\]",
            tag("ref"),
            tag("query"),
            tag("table"),
            tag("list")
        ))
        .expect("valid regex")
    });
    let mut blocked = vec![false; text.len()];
    let mut block = |r: Range<usize>| blocked[r].iter_mut().for_each(|b| *b = true);
    // Code: what blanking it changes (fences, their content, spans).
    let blanked = crate::formats::code_blanked(text);
    let (a, b) = (text.as_bytes(), blanked.as_bytes());
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            let s = i;
            while i < a.len() && a[i] != b[i] {
                i += 1;
            }
            block(s..i);
        } else {
            i += 1;
        }
    }
    for m in TAGS.find_iter(&blanked) {
        block(m.range());
    }
    for m in crate::markdown::LINKS.find_iter(&blanked) {
        block(m.range());
    }
    for r in formulas_and_addresses(text, &blanked) {
        block(r);
    }
    // Line by line: indented code (after a blank line or more code, not a list item) and
    // link reference definitions.
    let mut code = false;
    let mut prev_blank = true;
    let mut ls = 0;
    for line in text.split_inclusive('\n') {
        let le = ls + line.len();
        let l = line.trim_end_matches(['\n', '\r']);
        let t = l.trim_start();
        let indent = l.len() - t.len();
        let list = t.starts_with(['-', '*', '+']) || t.starts_with(|c: char| c.is_ascii_digit());
        code =
            !t.is_empty() && (l.starts_with('\t') || indent >= 4) && !list && (prev_blank || code);
        let definition = indent <= 3 && t.starts_with('[') && t.contains("]:");
        if code || definition {
            block(ls..le);
        }
        prev_blank = t.is_empty();
        ls = le;
    }
    blocked
}

/// The formulas, links and bare addresses of `text`, whose code is blank in `blanked`, by the
/// core's rules ([`crate::markdown::Marks`]), which the views read paragraph by paragraph.
fn formulas_and_addresses(text: &str, blanked: &str) -> Vec<Range<usize>> {
    use crate::markdown::{Marks, address_at, math_block};
    if !["$", "www.", "http", "]("].iter().any(|m| text.contains(m)) {
        return Vec::new();
    }
    let mut out = Vec::new();
    let code = |i: usize| text.as_bytes()[i] != blanked.as_bytes()[i];
    let mut ls = 0;
    let lines: Vec<&str> = text.lines().collect();
    // Where each line starts, and the text's end.
    let mut at: Vec<usize> = Vec::with_capacity(lines.len() + 1);
    for l in text.split_inclusive('\n') {
        at.push(ls);
        ls += l.len();
    }
    at.push(ls);
    let entry = |l: &str| {
        let t = l.trim_start();
        let digits = t.bytes().take_while(u8::is_ascii_digit).count();
        ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m))
            || digits > 0 && t[digits..].starts_with(['.', ')'])
    };
    // The lines of tables: a header, the row of dashes below it and what follows with a `|`.
    let mut table = vec![false; lines.len()];
    let dashes =
        |l: &str| l.contains('|') && l.contains('-') && l.chars().all(|c| "|-: \t\r".contains(c));
    for j in 1..lines.len() {
        if dashes(lines[j]) && lines[j - 1].contains('|') {
            table[j - 1] = true;
            table[j] = true;
        } else if table[j - 1] && lines[j].contains('|') {
            table[j] = true;
        }
    }
    let mut k = 0;
    while k < lines.len() {
        if lines[k].trim_start().starts_with("$$")
            && !code(at[k] + lines[k].len() - lines[k].trim_start().len())
            && let Some((_, end)) = math_block(&lines, k)
        {
            out.push(at[k]..at[end]);
            k = end;
            continue;
        }
        // The lines of one paragraph or list item; a table's rows are read cell by cell.
        let mut end = k + 1;
        while end < lines.len()
            && !table[k]
            && !table[end]
            && !lines[end].trim().is_empty()
            && !lines[end].trim_start().starts_with('#')
            && !entry(lines[end])
        {
            end += 1;
        }
        let (from, part) = (at[k], &text[at[k]..at[end]]);
        let marks = Marks::of(part);
        for (i, c) in part.char_indices() {
            if code(from + i) {
                continue;
            }
            let len = match c {
                '$' => marks.math_at(i).map(|m| m.len),
                'h' | 'w' => address_at(part, i).map(|a| a.len),
                '[' => marks.link_at(i).map(|l| l.len),
                _ => None,
            };
            if let Some(n) = len {
                out.push(from + i..from + i + n);
            }
        }
        k = end;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(name: &str, pattern: &str, url: &str, text: Option<&str>) -> Spec {
        Spec {
            name: name.into(),
            pattern: pattern.into(),
            url: url.into(),
            text: text.map(str::to_string),
        }
    }

    fn tracker() -> Autolinks {
        Autolinks::compile(vec![spec(
            "tracker",
            r"BUG-(\d+)",
            "https://issues.example.com/browse/BUG-$1",
            None,
        )])
        .unwrap()
    }

    fn no_key(_: &str) -> bool {
        false
    }

    fn linked(a: &Autolinks, text: &str) -> String {
        a.apply(text, Which::All, &no_key).into_owned()
    }

    /// <tyr-item id="211d8373-a409-4a06-aa37-6c88d8583be7" type="unittest">
    /// Templates take `$1`, `${1}`, `$name`, `${name}`, `$0` and `$$`; `$1a` names the group
    /// `1a` and is refused with the `${1}a` to write instead; a group the match lacks is
    /// refused with the groups it has.
    /// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn templates() {
        let a = Autolinks::compile(vec![spec(
            "t",
            r"(?P<proj>[A-Z]+)-(\d+)",
            "https://example.com/${proj}/$2/${2}x?all=$0&cost=$$5",
            Some("$proj #$2"),
        )])
        .unwrap();
        let f = a.find("see ABC-12 now", Which::All, &no_key);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].range, 4..10);
        assert_eq!(f[0].text, "ABC #12");
        assert_eq!(
            f[0].url,
            "https://example.com/ABC/12/12x?all=ABC-12&cost=$5"
        );
        let err = |url: &str| {
            Autolinks::compile(vec![spec("t", r"BUG-(\d+)", url, None)])
                .unwrap_err()
                .join("\n")
        };
        assert_eq!(
            err("https://example.com/$1a"),
            "autolinks 't': url: '$1a' names the group '1a'; write '${1}a' for group 1 followed by 'a'"
        );
        assert_eq!(
            err("https://example.com/$2"),
            "autolinks 't': url: '$2' names no group of the match (it has 0, 1)"
        );
        assert_eq!(
            err("https://example.com/${x"),
            "autolinks 't': url: '${' without its '}' in 'https://example.com/${x'"
        );
    }

    /// <tyr-item id="5ff724ee-f8d8-462d-9dcc-587ece7f198c" type="unittest">
    /// Each problem of a rule is its own message naming the rule: an expression that does not
    /// compile or matches empty text, a url that is not http(s), has no host, a group
    /// before its host's end or a character an address cannot hold, a text of two lines, a
    /// bad or repeated name.
    /// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rules_are_checked() {
        let err = |s: Vec<Spec>| Autolinks::compile(s).unwrap_err();
        let u = "https://example.com/$1";
        assert_eq!(
            err(vec![spec("t", r"BUG-(\d+", u, None)]),
            ["autolinks 't': match: 'BUG-(\\d+' is not a valid regular expression: unclosed group"]
        );
        assert_eq!(
            err(vec![spec("t", r"x*", "https://example.com/", None)]),
            ["autolinks 't': match: 'x*' matches empty text; it must match at least one character"]
        );
        for (url, msg) in [
            (
                "javascript:alert($1)",
                "it must start with 'https://' or 'http://', written out (no other scheme)",
            ),
            (
                "$0",
                "it must start with 'https://' or 'http://', written out (no other scheme)",
            ),
            ("https:///$1", "no host after '//'"),
            (
                "https://example.com$1",
                "the host must be written out: put '/' after 'example.com', before the first group",
            ),
            ("https://$1.example.com/", "no host after '//'"),
            (
                "https://example.com/a b/$1",
                "a space cannot be in an address; write it percent-encoded (%20)",
            ),
            (
                "https://example.com/(x)/$1",
                "'(' cannot be in an address; write it percent-encoded (%28)",
            ),
            (
                "https://example.com/\u{1b}/$1",
                "the character U+001B cannot be in an address; write it percent-encoded (%1B)",
            ),
        ] {
            assert_eq!(
                err(vec![spec("t", r"BUG-(\d+)", url, None)]),
                [format!("autolinks 't': url: {msg}")],
                "{url}"
            );
        }
        assert_eq!(
            err(vec![spec("t", r"BUG-(\d+)", u, Some("a\nb"))]),
            ["autolinks 't': text: a link's text is one line"]
        );
        assert_eq!(
            err(vec![
                spec("t", r"BUG-(\d+)", u, None),
                spec("t", r"X-(\d+)", u, None),
                spec("2x", r"Y-(\d+)", u, None),
                spec("z", r"Z-\d+", u, Some("$3")),
            ]),
            [
                "autolinks 't': defined twice",
                "autolinks '2x': not a valid name (a letter, then letters, digits, '_', '-', '.')",
                "autolinks 'z': url: '$1' names no group of the match (it has 0)",
                "autolinks 'z': text: '$3' names no group of the match (it has 0)",
            ]
        );
        let a = tracker();
        assert_eq!(a.resolve(&["tracker".into()]), Ok(vec![0]));
        assert_eq!(
            a.resolve(&["wiki".into()]),
            Err("no autolink named 'wiki' (rules: tracker)".into())
        );
        assert_eq!(
            a.resolve(&["tracker".into(), "tracker".into()]),
            Err("'tracker' is listed twice".into())
        );
    }

    /// <tyr-item id="e597d148-e81f-4f06-8e05-95331a5de10a" type="unittest">
    /// A group's value is percent-encoded in the address (a space, `/`, `)`, `"`, `ü` and
    /// an escape character), never in the text, whose Markdown characters are escaped;
    /// only http and https addresses come out.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn values_are_encoded() {
        let a = Autolinks::compile(vec![spec(
            "wiki",
            r"wiki:(\S+)",
            "https://wiki.example.com/page/$1",
            Some("$1"),
        )])
        .unwrap();
        let f = a.find("wiki:a/b)\"ü\u{1b}x", Which::All, &no_key);
        assert_eq!(
            f[0].url,
            "https://wiki.example.com/page/a%2Fb%29%22%C3%BC%1Bx"
        );
        assert_eq!(f[0].text, "a/b)\"ü\u{1b}x");
        assert_eq!(percent_encode("a b-c._~"), "a%20b-c._~");
        assert_eq!(
            linked(&a, "see wiki:*a_b*"),
            "see [\\*a\\_b\\*](https://wiki.example.com/page/%2Aa_b%2A)"
        );
        for f in a.find("wiki:x wiki:<y> wiki:'z'", Which::All, &no_key) {
            assert!(f.url.starts_with("https://wiki.example.com/page/"));
            assert!(
                !f.url.contains(['<', '>', '\'', ' ', '(', ')']),
                "{}",
                f.url
            );
        }
    }

    /// <tyr-item id="1d6d2036-9049-4dee-ab9e-62eecb5fbc45" type="unittest">
    /// A match becomes a link only in prose: not inside a word (a hyphen between letters
    /// or digits joins one, a lone or doubled hyphen, `/` and `.` do not), nor in code
    /// (span, fence, indented), a link, an address, math, a footnote, a definition, HTML or
    /// a tyr tag; not across a line or a table cell, and not when it is a key tyr knows. A
    /// rejected match hides no other.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn only_in_prose() {
        let a = tracker();
        let url = "https://issues.example.com/browse/BUG-1";
        assert_eq!(linked(&a, "BUG-1."), format!("[BUG-1]({url})."));
        assert_eq!(
            linked(&a, "(BUG-1, **BUG-1**)"),
            format!("([BUG-1]({url}), **[BUG-1]({url})**)")
        );
        for text in [
            "XBUG-1",
            "BUG-12x",
            "12-BUG-345",
            "FEAT-12-BUG-345",
            "BUG-345-V2",
            "BUG-1-2",
            "BUG-1_x",
            "x_BUG-1",
            "`BUG-1`",
            "```\nBUG-1\n```",
            "text\n\n    BUG-1\n",
            "[BUG-1](https://example.com/)",
            "[see](https://example.com/BUG-1)",
            "[BUG-1][ref]",
            "<https://example.com/BUG-1>",
            "https://example.com/BUG-1",
            "[^BUG-1]",
            "[x]: https://example.com/ BUG-1",
            "<!-- BUG-1 -->",
            "<span title=\"BUG-1\">x</span>",
            "$x = BUG-1$",
            "$x =\nBUG-1$",
            "$`BUG-1 $`$",
            "$$\nBUG-1\n$$",
            "www.example.com/BUG-1",
            "https://example.com/(BUG-1)/x",
            "<tyr-ref target=\"1234abcd\">BUG-1</tyr-ref>",
            "<tyr-query q=\"BUG-1\"/>",
            "<tyr-table columns=\"key\">\n| BUG-1 |\n</tyr-table>",
        ] {
            assert_eq!(linked(&a, text), text, "{text}");
        }
        // Underscores alone are emphasis, not a word; nor is a dollar amount math.
        assert_eq!(linked(&a, "_BUG-1_"), format!("_[BUG-1]({url})_"));
        assert_eq!(linked(&a, "__BUG-1__"), format!("__[BUG-1]({url})__"));
        assert_eq!(
            linked(&a, "- $5\n- BUG-1 10$"),
            format!("- $5\n- [BUG-1]({url}) 10$")
        );
        assert_eq!(
            linked(&a, "costs $5 and BUG-1 costs $6"),
            format!("costs $5 and [BUG-1]({url}) costs $6")
        );
        // A hyphen joins only between letters or digits; `/` and `.` never join.
        let one = format!("[BUG-1]({url})");
        let two = "[BUG-2](https://issues.example.com/browse/BUG-2)";
        for (text, want) in [
            ("- BUG-1", format!("- {one}")),
            ("-BUG-1", format!("-{one}")),
            ("--BUG-1", format!("--{one}")),
            ("BUG-1-", format!("{one}-")),
            ("BUG-1 - done", format!("{one} - done")),
            ("BUG-1/BUG-2", format!("{one}/{two}")),
            ("BUG-1.BUG-2", format!("{one}.{two}")),
        ] {
            assert_eq!(linked(&a, text), want, "{text}");
        }
        // A link's address with parentheses, a formula over lines that start with a bar; a
        // table's rows are read each for itself.
        for text in ["[x](docs/(a)/BUG-1.md)", "$|x| =\n|BUG-1|$ is"] {
            assert_eq!(linked(&a, text), text);
        }
        assert_eq!(
            linked(&a, "| $a |\n|---|\n| b$ BUG-1 |\n| $c |"),
            format!("| $a |\n|---|\n| b$ {one} |\n| $c |")
        );
        // Inside a word, then a match further on: the first rejection hides nothing.
        assert_eq!(linked(&a, "XBUG-1 BUG-1"), format!("XBUG-1 [BUG-1]({url})"));
        let lines = Autolinks::compile(vec![spec(
            "t",
            r"BUG\s+\d+|A\|B",
            "https://example.com/$0",
            None,
        )])
        .unwrap();
        assert_eq!(linked(&lines, "BUG\n1 A|B"), "BUG\n1 A|B");
        assert_eq!(
            linked(&lines, "BUG 1"),
            "[BUG 1](https://example.com/BUG%201)"
        );
        // A key of an item tyr knows is the item's, not the other tool's.
        assert_eq!(a.apply("BUG-1", Which::All, &|k| k == "BUG-1"), "BUG-1");
        assert!(matches!(
            a.apply("no mention", Which::All, &no_key),
            Cow::Borrowed(_)
        ));
        assert!(matches!(
            a.apply("`BUG-1`", Which::All, &no_key),
            Cow::Borrowed(_)
        ));
    }

    /// <tyr-item id="4e912f05-c84c-408b-bc69-9278cc1c95e4" type="unittest">
    /// Of overlapping matches the leftmost wins; at the same place the rule listed first,
    /// in the model's order or the order of a list naming the rules; an empty list links
    /// nothing; a shorter match that a hyphen joins to more of an id is none.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn precedence() {
        let a = Autolinks::compile(vec![
            spec("short", r"AB-\d+", "https://a.example.com/$0", None),
            spec("long", r"AB-\d+-\d+", "https://b.example.com/$0", None),
            spec("later", r"B-\d+-\d+", "https://c.example.com/$0", None),
        ])
        .unwrap();
        let urls = |which| -> Vec<String> {
            (a.find("x AB-1-2 y", which, &no_key).into_iter())
                .map(|f| f.url)
                .collect()
        };
        // `short`'s `AB-1` ends where a hyphen joins `-2`: inside the id, so not a match.
        assert_eq!(urls(Which::All), ["https://b.example.com/AB-1-2"]);
        assert_eq!(urls(Which::Only(&[0])), Vec::<String>::new());
        assert_eq!(urls(Which::Only(&[1, 0])), ["https://b.example.com/AB-1-2"]);
        assert_eq!(urls(Which::Only(&[2])), Vec::<String>::new());
        assert_eq!(urls(Which::NONE), Vec::<String>::new());
        // The leftmost start wins whatever the order.
        let f = a.find("AB-1-2", Which::Only(&[2, 1]), &no_key);
        assert_eq!(f.len(), 1);
        assert_eq!(f[0].rule, 1);
        // Two matches at the same place: the rule listed first.
        let same = Autolinks::compile(vec![
            spec("short", r"AB-\d+", "https://a.example.com/$0", None),
            spec("any", r"[A-Z]+-\d+", "https://d.example.com/$0", None),
        ])
        .unwrap();
        let rule = |which| same.find("x AB-1 y", which, &no_key)[0].rule;
        assert_eq!(rule(Which::All), 0);
        assert_eq!(rule(Which::Only(&[1, 0])), 1);
    }

    /// <tyr-item id="45e0f820-ba8b-43c5-86e2-cdc58309d73e" type="unittest">
    /// A hyphen between letters or digits joins an id: `BUG-345` is not linked inside
    /// `12-BUG-345`, `X12-BUG-345` or `BUG-345-V2`; a rule for the longer id links it
    /// whole, in either order, and the shorter one beside it still links.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hyphen_joins_an_id() {
        let bug = spec(
            "bug",
            r"BUG-\d+",
            "https://issues.example.com/browse/$0",
            None,
        );
        let long = spec(
            "long",
            r"\d+-BUG-\d+",
            "https://wiki.example.com/id/$0",
            None,
        );
        let text = "see 12-BUG-345 and BUG-7.";
        let alone = Autolinks::compile(vec![bug.clone()]).unwrap();
        assert_eq!(
            linked(&alone, text),
            "see 12-BUG-345 and [BUG-7](https://issues.example.com/browse/BUG-7)."
        );
        assert_eq!(linked(&alone, "BUG-345-V2"), "BUG-345-V2");
        for rules in [vec![bug.clone(), long.clone()], vec![long, bug]] {
            let a = Autolinks::compile(rules).unwrap();
            assert_eq!(
                linked(&a, text),
                concat!(
                    "see [12-BUG-345](https://wiki.example.com/id/12-BUG-345) and ",
                    "[BUG-7](https://issues.example.com/browse/BUG-7)."
                )
            );
            assert_eq!(linked(&a, "X12-BUG-345"), "X12-BUG-345");
        }
    }

    /// <tyr-item id="1629fdc1-d0a5-40f2-a1ba-dd6b955874f8" type="unittest">
    /// A match that names an item is left as written: a key or another unique value, an
    /// id, a short id of 8 hex digits or more that only one id starts with, and a match
    /// inside such a name (`REF-24` in `SW-REF-24`, `#12` in `PR-#12`). A longer match
    /// that only holds a key as a part (`42-AB-12`) is a link; so is a prefix two ids
    /// share, or one shorter than 8.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_of_items_stay() {
        let ids = Ids::new([
            "3f2a9c1d-5b7e-4c0a-9d1e-2b3c4d5e6f70",
            "77aa0000-0000-4000-8000-000000000001",
            "77aa0000-0000-4000-8000-000000000002",
        ]);
        let values = ["SW-REF-24", "OLD-7", "AB-12", "PR-#12"];
        let known = |s: &str| names_an_item(s, |v| values.contains(&v), [&ids]);
        let a = Autolinks::compile(vec![
            spec(
                "long",
                r"\d+-[A-Z]+-\d+",
                "https://wiki.example.com/id/$0",
                None,
            ),
            spec(
                "any",
                r"[A-Z]+-\d+",
                "https://issues.example.com/browse/$0",
                None,
            ),
            spec("pr", r"#\d+", "https://issues.example.com/pull/$0", None),
            spec(
                "hash",
                r"\b[0-9a-fA-F]{7,40}\b(?:-[0-9a-f-]+)?",
                "https://git.example.com/c/$0",
                None,
            ),
        ])
        .unwrap();
        let shown = |text: &str| -> Vec<String> {
            (a.find(text, Which::All, &known).into_iter())
                .map(|f| f.text)
                .collect()
        };
        assert_eq!(
            shown("SW-REF-24, OLD-7 and AB-12, PR-#12"),
            Vec::<String>::new()
        );
        assert_eq!(shown("42-AB-12 and BUG-1"), ["42-AB-12", "BUG-1"]);
        assert_eq!(
            shown("3f2a9c1d, 3F2A9C1D5B7E, 3f2a9c1d-5b7e-4c0a-9d1e-2b3c4d5e6f70"),
            Vec::<String>::new()
        );
        assert_eq!(
            shown("77aa0000, 3f2a9c1, 3f2a9c1e"),
            ["77aa0000", "3f2a9c1", "3f2a9c1e"]
        );
        assert!(ids.names_one("77aa0000-0000-4000-8000-000000000002"));
        assert!(!ids.names_one("77aa0000-0"));
        assert!(!ids.names_one("3f2a-9c1"));
        assert!(!ids.names_one("3f2a-9c1d"));
        assert!(ids.names_one("3f2a9c1d-5b7e"));
        assert!(!Ids::default().names_one("3f2a9c1d"));
        assert_eq!(token_around("(BUG-1-)", &(1..6)), 1..6);
        assert_eq!(token_around("x SW-REF-24.", &(5..11)), 2..11);
        let long = format!("{}-BUG-1", "a".repeat(500));
        assert_eq!(token_around(&long, &(501..506)), 373..506);
    }

    /// <tyr-item id="f7d5fe39-9892-4106-975e-eb90b24cb22e" type="unittest">
    /// From the model's JSON, as the web UI reads it, the rules and each item type's and
    /// field's choice come back as the model has them; without rules there is nothing.
    /// <tyr-link type="verifies" target="d49ebe9d-5fb9-4447-88fc-cd08e9ce2ae9"></tyr-link>
    /// </tyr-item>
    #[test]
    fn from_the_models_json() {
        let m = crate::model::Model::from_str(
            concat!(
                "autolinks:\n",
                "  - {name: bug, match: 'BUG-(\\d+)', url: 'https://issues.example.com/$1'}\n",
                "  - {name: wiki, match: 'W-(\\d+)', url: 'https://wiki.example.com/$1'}\n",
                "items:\n  - name: a\n    autolinks: [wiki]\n    fields:\n",
                "      - {name: why, type: markdown, autolinks: [wiki, bug]}\n",
                "      - {name: more, type: markdown}\n",
                "      - {name: log, type: text, autolinks: [bug]}\n",
                "      - {name: notes, type: text}\n",
                "  - name: b\n",
            ),
            std::path::Path::new("/p"),
            std::path::Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        let l = ModelLinks::from_model_json(&m.to_json()).unwrap();
        assert_eq!(l.rules.len(), 2);
        assert_eq!(l.for_item("a"), Which::Only(&[1]));
        assert_eq!(l.for_item("b"), Which::All);
        assert_eq!(l.for_field("a", "why"), Which::Only(&[1, 0]));
        assert_eq!(l.for_field("a", "more"), Which::All);
        assert_eq!(l.for_field("a", "log"), Which::Only(&[0]));
        assert_eq!(l.for_field("a", "notes"), Which::NONE);
        assert_eq!(l.for_field("b", "nothing"), Which::NONE);
        let none = crate::model::Model::from_str(
            "items:\n  - name: a\n",
            std::path::Path::new("/p"),
            std::path::Path::new("/p/tyr-model.yaml"),
        )
        .unwrap();
        assert!(ModelLinks::from_model_json(&none.to_json()).is_none());
    }

    /// <tyr-item id="6f36487d-9c4e-4630-b95d-d8a0cde6a146" type="unittest">
    /// Finding links in 5000 item texts with three rules, most texts mentioning nothing,
    /// each match asked whether it names one of 5000 items, searches only the texts that
    /// mention something, each once; a rule rejected over a long text costs one pass over it.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fast_enough() {
        let a = Autolinks::compile(vec![
            spec(
                "bug",
                r"BUG-(\d+)",
                "https://issues.example.com/BUG-$1",
                None,
            ),
            spec("wiki", r"WIKI:(\w+)", "https://wiki.example.com/$1", None),
            spec("cr", r"CR(\d{4})", "https://cr.example.com/$1", None),
        ])
        .unwrap();
        let texts: Vec<String> = (0..5000)
            .map(|i| {
                let mention = if i % 10 == 0 { " See BUG-12." } else { "" };
                format!(
                    "### Requirement {i}\n\nThe system shall stop within {i} ms of the request, \
                     measured as `elapsed` from the signal.{mention}\n"
                )
            })
            .collect();
        let keys: std::collections::HashSet<String> =
            (0..5000).map(|i| format!("SW-{i}")).collect();
        let ids: Vec<String> = (0..5000u32)
            .map(|i| {
                format!(
                    "{:08x}-0000-4000-8000-{i:012}",
                    i.wrapping_mul(2_654_435_761)
                )
            })
            .collect();
        let ids = Ids::new(ids.iter().map(String::as_str));
        let known = |s: &str| names_an_item(s, |v| keys.contains(v), [&ids]);
        let find_all =
            || -> usize { (texts.iter().map(|t| a.find(t, Which::All, &known).len())).sum() };
        let (n, steps) = crate::growth::steps(find_all);
        assert_eq!(n, 500);
        let mentioning: usize = (texts.iter().filter(|t| t.contains("BUG")))
            .map(String::len)
            .sum();
        assert!((1..=mentioning as u64).contains(&steps), "{steps} bytes");
        // Rules whose matches are rejected over long runs (lines, code, words) cost one
        // pass, not one per character, of 20 000 each.
        let greedy = Autolinks::compile(vec![
            spec("all", r"(?s)X.+", "https://example.com/$0", None),
            spec("word", r"\w+-\d+", "https://example.com/$0", None),
        ])
        .unwrap();
        let long = [
            format!("X{}", "a\n".repeat(10_000)),
            format!("`{}`", "X".repeat(20_000)),
            format!("q{}-1", "w".repeat(20_000)),
            format!("{}-1x", "w".repeat(20_000)),
        ];
        for t in &long {
            let (_, steps) = crate::growth::steps(|| greedy.find(t, Which::All, &no_key));
            let once = t.len() as u64;
            assert!((1..=3 * once).contains(&steps), "{steps} bytes of {once}");
        }
    }
}
