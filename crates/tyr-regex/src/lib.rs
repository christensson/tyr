//! What tyr uses of the `regex` crate, over one of its engines (the PikeVM) in place of the
//! five it chooses between: for the browser app, whose texts are short. The same parser and
//! compiler, so the same expressions, matches and messages (ADR 0020, "One regex engine").
//!
//! Only what the core calls is here. A method it starts to use goes in too, as the `regex`
//! crate has it, and into the comparison with that crate below. What differs is only which sizes are refused: the `regex`
//! crate also refuses an expression whose backward form alone is over the limit, holds a set to
//! it as a whole, not each expression, and takes a few hundred plain words at any size. The
//! browser never judges a model, the program does.

use std::borrow::Cow;
use std::ops::{Index, Range};
use std::sync::{Arc, Mutex};

use regex_automata::nfa::thompson::{self, pikevm};
use regex_automata::util::{captures, iter, syntax};
use regex_automata::{Input, PatternID};
use regex_syntax::hir::{Hir, HirKind};

/// An expression that is not valid, or too large.
#[derive(Debug, Clone)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

/// A compiled expression; a clone shares it.
#[derive(Clone)]
pub struct Regex(Arc<Inner>);

struct Inner {
    source: String,
    vm: pikevm::PikeVM,
    /// Used again by the next search; a search inside another makes its own.
    caches: Mutex<Vec<pikevm::Cache>>,
}

impl std::fmt::Debug for Regex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Regex").field(&self.as_str()).finish()
    }
}

impl Regex {
    pub fn new(source: &str) -> Result<Regex, Error> {
        RegexBuilder::new(source).build()
    }

    pub fn as_str(&self) -> &str {
        &self.0.source
    }

    fn cached<R>(&self, f: impl FnOnce(&pikevm::PikeVM, &mut pikevm::Cache) -> R) -> R {
        let free = self.0.caches.lock().unwrap().pop();
        let mut cache = free.unwrap_or_else(|| self.0.vm.create_cache());
        let r = f(&self.0.vm, &mut cache);
        self.0.caches.lock().unwrap().push(cache);
        r
    }

    pub fn is_match(&self, text: &str) -> bool {
        self.cached(|vm, c| vm.is_match(c, text))
    }

    pub fn find<'t>(&self, text: &'t str) -> Option<Match<'t>> {
        self.find_iter(text).next()
    }

    pub fn find_iter<'r, 't>(&'r self, text: &'t str) -> impl Iterator<Item = Match<'t>> + 'r
    where
        't: 'r,
    {
        self.captures_iter(text).map(|c| c.get(0).unwrap())
    }

    pub fn captures<'t>(&self, text: &'t str) -> Option<Captures<'t>> {
        self.captures_iter(text).next()
    }

    /// The groups of the first match from byte `at` on, which sees the text before it.
    pub fn captures_at<'t>(&self, text: &'t str, at: usize) -> Option<Captures<'t>> {
        let mut found = self.0.vm.create_captures();
        let input = Input::new(text).range(at..);
        self.cached(|vm, c| vm.search(c, &input, &mut found));
        found.is_match().then_some(Captures { text, found })
    }

    pub fn captures_iter<'r, 't>(&'r self, text: &'t str) -> CaptureMatches<'r, 't> {
        CaptureMatches {
            re: self,
            text,
            at: iter::Searcher::new(Input::new(text)),
        }
    }

    pub fn captures_len(&self) -> usize {
        self.0.vm.get_nfa().group_info().group_len(PatternID::ZERO)
    }

    pub fn capture_names(&self) -> impl Iterator<Item = Option<&str>> {
        (self.0.vm.get_nfa().group_info()).pattern_names(PatternID::ZERO)
    }

    pub fn replace_all<'t>(&self, text: &'t str, mut by: impl Replacer) -> Cow<'t, str> {
        let mut found = self.captures_iter(text).peekable();
        if found.peek().is_none() {
            return Cow::Borrowed(text);
        }
        let (mut out, mut last) = (String::new(), 0);
        for c in found {
            let m = c.get(0).unwrap();
            out.push_str(&text[last..m.start()]);
            by.replace_append(&c, &mut out);
            last = m.end();
        }
        out.push_str(&text[last..]);
        Cow::Owned(out)
    }
}

pub struct CaptureMatches<'r, 't> {
    re: &'r Regex,
    text: &'t str,
    at: iter::Searcher<'t>,
}

impl<'t> Iterator for CaptureMatches<'_, 't> {
    type Item = Captures<'t>;

    fn next(&mut self) -> Option<Captures<'t>> {
        let mut found = self.re.0.vm.create_captures();
        let (re, at) = (self.re, &mut self.at);
        re.cached(|vm, cache| {
            at.advance(|input| {
                vm.search(cache, input, &mut found);
                Ok(found.get_match())
            })
        })?;
        Some(Captures {
            text: self.text,
            found,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Match<'t> {
    text: &'t str,
    start: usize,
    end: usize,
}

impl<'t> Match<'t> {
    pub fn start(&self) -> usize {
        self.start
    }

    pub fn end(&self) -> usize {
        self.end
    }

    #[allow(clippy::len_without_is_empty)]
    pub fn len(&self) -> usize {
        self.end - self.start
    }

    pub fn range(&self) -> Range<usize> {
        self.start..self.end
    }

    pub fn as_str(&self) -> &'t str {
        &self.text[self.range()]
    }
}

#[derive(Debug)]
pub struct Captures<'t> {
    text: &'t str,
    found: captures::Captures,
}

impl<'t> Captures<'t> {
    pub fn get(&self, group: usize) -> Option<Match<'t>> {
        let s = self.found.get_group(group)?;
        Some(Match {
            text: self.text,
            start: s.start,
            end: s.end,
        })
    }

    pub fn name(&self, name: &str) -> Option<Match<'t>> {
        let s = self.found.get_group_by_name(name)?;
        Some(Match {
            text: self.text,
            start: s.start,
            end: s.end,
        })
    }
}

impl Index<usize> for Captures<'_> {
    type Output = str;

    fn index(&self, group: usize) -> &str {
        self.get(group)
            .map_or_else(|| panic!("no group {group}"), |m| m.as_str())
    }
}

impl Index<&str> for Captures<'_> {
    type Output = str;

    fn index(&self, name: &str) -> &str {
        self.name(name)
            .map_or_else(|| panic!("no group {name}"), |m| m.as_str())
    }
}

/// What a match becomes: a template with `$1`, `${name}`, or a function of its groups.
pub trait Replacer {
    fn replace_append(&mut self, c: &Captures<'_>, out: &mut String);
}

impl Replacer for &str {
    fn replace_append(&mut self, c: &Captures<'_>, out: &mut String) {
        c.found.interpolate_string_into(c.text, self, out);
    }
}

impl<F: FnMut(&Captures<'_>) -> T, T: AsRef<str>> Replacer for F {
    fn replace_append(&mut self, c: &Captures<'_>, out: &mut String) {
        out.push_str(self(c).as_ref());
    }
}

pub struct RegexBuilder {
    source: String,
    size: usize,
    multi_line: bool,
}

impl RegexBuilder {
    pub fn new(source: &str) -> RegexBuilder {
        RegexBuilder {
            source: source.to_string(),
            size: 10 * (1 << 20),
            multi_line: false,
        }
    }

    pub fn size_limit(&mut self, bytes: usize) -> &mut Self {
        self.size = bytes;
        self
    }

    pub fn multi_line(&mut self, yes: bool) -> &mut Self {
        self.multi_line = yes;
        self
    }

    pub fn build(&self) -> Result<Regex, Error> {
        let how = syntax::Config::new().multi_line(self.multi_line);
        let hir = syntax::parse_with(&self.source, &how).map_err(|e| Error(e.to_string()))?;
        let limit = (!is_word_list(&hir)).then_some(self.size);
        let nfa = thompson::Compiler::new()
            .configure(thompson::Config::new().nfa_size_limit(limit))
            .build_from_hir(&hir)
            .map_err(|e| {
                Error(match e.size_limit() {
                    Some(n) => format!("Compiled regex exceeds size limit of {n} bytes."),
                    None => e.to_string(),
                })
            })?;
        let vm = pikevm::PikeVM::new_from_nfa(nfa).map_err(|e| Error(e.to_string()))?;
        Ok(Regex(Arc::new(Inner {
            source: self.source.clone(),
            vm,
            caches: Mutex::default(),
        })))
    }
}

/// Whether `hir` is nothing but 3,000 words or more, one of which is to be found: the
/// `regex` crate has an engine for those that no size limit holds for.
fn is_word_list(hir: &Hir) -> bool {
    let p = hir.properties();
    let many = matches!(hir.kind(), HirKind::Alternation(words) if words.len() >= 3000);
    many && p.is_alternation_literal() && p.explicit_captures_len() == 0
}

/// Which of several expressions match a text.
#[derive(Debug, Clone)]
pub struct RegexSet(Vec<Regex>);

impl RegexSet {
    pub fn matches(&self, text: &str) -> SetMatches {
        SetMatches(self.0.iter().map(|r| r.is_match(text)).collect())
    }
}

pub struct SetMatches(Vec<bool>);

impl SetMatches {
    pub fn matched(&self, i: usize) -> bool {
        self.0[i]
    }

    pub fn matched_any(&self) -> bool {
        self.0.contains(&true)
    }
}

pub struct RegexSetBuilder {
    sources: Vec<String>,
    size: usize,
}

impl RegexSetBuilder {
    pub fn new<S: AsRef<str>>(sources: impl IntoIterator<Item = S>) -> RegexSetBuilder {
        RegexSetBuilder {
            sources: sources
                .into_iter()
                .map(|s| s.as_ref().to_string())
                .collect(),
            size: 10 * (1 << 20),
        }
    }

    pub fn size_limit(&mut self, bytes: usize) -> &mut Self {
        self.size = bytes;
        self
    }

    pub fn build(&self) -> Result<RegexSet, Error> {
        let each = self.sources.iter();
        let each = each.map(|s| RegexBuilder::new(s).size_limit(self.size).build());
        Ok(RegexSet(each.collect::<Result<_, _>>()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn root() -> PathBuf {
        let here = Path::new(env!("CARGO_MANIFEST_DIR"));
        here.ancestors().nth(2).unwrap().to_path_buf()
    }

    /// The files below `dir`, in order.
    fn files(dir: &Path) -> Vec<PathBuf> {
        let mut out = Vec::new();
        let mut entries: Vec<PathBuf> = (std::fs::read_dir(dir).unwrap())
            .map(|e| e.unwrap().path())
            .collect();
        entries.sort();
        for path in entries {
            match path.is_dir() {
                true => out.extend(files(&path)),
                false => out.push(path),
            }
        }
        out
    }

    /// The expressions the core's sources write out. One put together there is no text to be
    /// read: each such place is known here, and `AWKWARD` holds what it gives.
    fn of_the_core() -> Vec<String> {
        let made = ["&format!(", "&spec.pattern)", "src)"];
        let mut out = Vec::new();
        for path in files(&root().join("crates/tyr-core/src")) {
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let code = std::fs::read_to_string(&path).unwrap();
            for start in ["Regex::new(", "RegexBuilder::new("] {
                for (_, rest) in code
                    .match_indices(start)
                    .map(|(i, s)| code.split_at(i + s.len()))
                {
                    let rest = rest.trim_start();
                    let raw = [("r#\"", "\"#"), ("r\"", "\""), ("\"", "\"")].iter();
                    let mut raw = raw.filter_map(|(a, b)| rest.strip_prefix(a)?.split_once(b));
                    match raw.next() {
                        Some((source, _)) => {
                            assert!(rest.starts_with('r') || !source.contains('\\'), "{source}");
                            out.push(source.to_string());
                        }
                        None => assert!(
                            made.iter().any(|m| rest.starts_with(m)),
                            "{}: an expression this test cannot read: {:.60}",
                            path.display(),
                            rest
                        ),
                    }
                }
            }
        }
        out
    }

    /// The expressions of the models in `examples` and `validation/cases`: the rules of
    /// autolinks, and the values of fields as the core asks for them.
    fn of_models() -> Vec<String> {
        let mut out = Vec::new();
        for dir in ["examples", "validation/cases"] {
            for path in files(&root().join(dir)) {
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if path.extension().is_none_or(|e| e != "yaml") {
                    continue;
                }
                for (key, value) in text.lines().filter_map(|l| l.split_once(": '")) {
                    let source = value.split('\'').next().unwrap();
                    if key.ends_with("match") {
                        out.push(source.to_string());
                    } else if key.ends_with("regex") {
                        out.push(format!("^(?:{source})$"));
                    }
                }
            }
        }
        out
    }

    /// Put together in the core, matching empty text, asking for Unicode, or wrong.
    const AWKWARD: &[&str] = &[
        r#"(?s)<!--.*?-->|<tyr-ref\b(?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>(?s:.*?)</tyr-ref\s*>)|</?[A-Za-z][^<>\n]*>|\[\^[^\]\n]*\]"#,
        r"BUG-(\d+)",
        r"(?i)\bticket #(?P<n>\d+)",
        r"(?P<k>\w+)=(?P<v>\w*)",
        r"\p{Lu}\w+",
        r"\p{Greek}+",
        r"(?m)^\s*$",
        r"(?m)^.*$",
        r"(?mR)^.*$",
        r"$",
        r"",
        r"a*",
        r"\b",
        r"\B",
        r"\Bing\B",
        r"[^\x00-\x7f]+",
        r"(a|b)?c|x*",
        r"(a|ab)(c|bcd)?",
        r"(?U)a+|b+",
        r"é|ü\b",
        r"(?i)ſ",
        r"(?i)straße",
        r"(?-u:\w)+",
        r"(?s).{3,7}",
        r"\d{100}",
        // Wrong ones.
        r"(",
        r"a**{",
        r"\p{Nope}",
        r"(?<x>a)(?<x>b)",
        r"(?-u:\xff)",
        r"(?=a)",
        r"(a)\1",
        r"\d{100}{100}{100}",
    ];

    /// The texts: of the examples about Markdown, cut into pieces as the app reads them;
    /// and made ones, short and awkward, or one long line.
    fn texts() -> Vec<String> {
        let root = root();
        let mut read = files(&root.join("examples/markdown"));
        read.push(root.join("examples/brake/requirements/overview.md"));
        let mut out = Vec::new();
        for path in read {
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            out.extend(text.split_inclusive("\n\n").map(str::to_string));
        }
        assert!(out.len() > 80, "{}", out.len());
        let crlf: Vec<String> = (out.iter().step_by(9))
            .map(|t| t.replace('\n', "\r\n"))
            .collect();
        out.extend(crlf);
        let words = [
            "é",
            "ß",
            "STRASSE",
            "straße",
            "ſ",
            "K",
            "Ωμέγα",
            "日本語",
            "🚀",
            "e\u{301}",
            "\u{feff}",
            "\u{a0}",
            "\u{2028}",
            "\u{200d}",
            "_",
            "-",
            " ",
            "\t",
            "\n",
            "\r\n",
            "\r",
            "a",
            "ab",
            "abcd",
            "cab",
            "xx",
            "k=v",
            "BUG-12",
            "Ticket #7",
            "٣",
            "ing",
            "seeing",
            "<tyr-ref target=\"x\"/>",
            "<a href='é'>",
            "</a>",
            "[t](u)",
            "[t][u]",
            "&amp;",
            "&#x1F680;",
            "`",
            "\"",
            "'",
            "<!--",
            "-->",
            "{#at}",
            "#L12-L14",
            ":rocket:",
            "lines 3-9",
            "- ",
            "1. ",
            "https://example.com/é",
        ];
        let mut seed = 7u64;
        let mut next = |n: usize| {
            seed = (seed.wrapping_mul(6364136223846793005)).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        out.extend(["", "\n", "\r\n\r\n"].map(str::to_string));
        out.extend(words.map(str::to_string));
        for length in [2, 3, 5, 9, 17, 40] {
            for _ in 0..10 {
                out.push((0..length).map(|_| words[next(words.len())]).collect());
            }
        }
        let long = |n: &mut dyn FnMut(usize) -> usize| -> String {
            let line = (0..500).map(|_| words[n(words.len())]);
            line.filter(|w| !w.contains(['\n', '\r'])).collect()
        };
        out.push(long(&mut next));
        out.push("a".repeat(3_000));
        out
    }

    /// What differs between the two for one text, `None` for nothing.
    fn differs(old: &regex::Regex, new: &Regex, text: &str) -> Option<&'static str> {
        let groups = old.captures_len();
        let a = old.captures_iter(text);
        let a: Vec<Vec<_>> = a
            .map(|c| (0..groups).map(|i| c.get(i).map(|m| m.range())).collect())
            .collect();
        let b = new.captures_iter(text);
        let b: Vec<Vec<_>> = b
            .map(|c| (0..groups).map(|i| c.get(i).map(|m| m.range())).collect())
            .collect();
        if a != b {
            return Some("groups");
        }
        if !(old.find_iter(text).map(|m| (m.range(), m.as_str())))
            .eq(new.find_iter(text).map(|m| (m.range(), m.as_str())))
            || old.find(text).map(|m| m.range()) != new.find(text).map(|m| m.range())
            || old.is_match(text) != new.is_match(text)
        {
            return Some("matches");
        }
        // From a place in the text on, which still sees the text before it.
        let mut places: Vec<usize> = text
            .char_indices()
            .map(|(i, _)| i)
            .step_by(5)
            .take(4)
            .collect();
        places.push(text.len());
        for at in places {
            let a = old.captures_at(text, at);
            let b = new.captures_at(text, at);
            let a = a.map(|c| (0..groups).map(|i| c.get(i).map(|m| m.range())).collect());
            let b: Option<Vec<_>> =
                b.map(|c| (0..groups).map(|i| c.get(i).map(|m| m.range())).collect());
            if a != b {
                return Some("a search from a place on");
            }
        }
        for by in ["", "[$0]", "$1x-${1}x-$$-$n-${k}-$", "[$2]"] {
            let (a, b) = (old.replace_all(text, by), new.replace_all(text, by));
            if a != b || matches!(a, Cow::Borrowed(_)) != matches!(b, Cow::Borrowed(_)) {
                return Some("replaced");
            }
        }
        let a = old.replace_all(text, |c: &regex::Captures| c[0].to_uppercase());
        (a != new.replace_all(text, |c: &Captures| c[0].to_uppercase())).then_some("replaced by")
    }

    /// <tyr-item id="ec691895-5b4f-428e-ade7-0d732169b01b" type="unittest">
    /// The browser finds what the program finds: every expression of the core's sources and
    /// of the models in the repository, and awkward and wrong ones, give the same matches,
    /// groups, group names, replacements and messages as the `regex` crate, on texts of the
    /// repository and made ones with letters of other scripts, CRLF, nothing, and one long line.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn same_matches_as_the_regex_crate() {
        let core = of_the_core();
        assert!(core.len() > 30, "{}", core.len());
        let models = of_models();
        assert!(models.iter().any(|m| m == r"BUG-(\d+)"), "{models:?}");
        let mut sources: Vec<String> = [core, models].concat();
        sources.extend(AWKWARD.iter().map(|s| s.to_string()));
        sources.sort();
        sources.dedup();
        let texts = texts();
        let mut refused = 0;
        for source in &sources {
            for lines in [false, true] {
                let a = (regex::RegexBuilder::new(source).multi_line(lines)).build();
                let b = RegexBuilder::new(source).multi_line(lines).build();
                let (a, b) = match (a, b) {
                    (Ok(a), Ok(b)) => (a, b),
                    (Err(a), Err(b)) => {
                        assert_eq!(a.to_string(), b.to_string());
                        refused += 1;
                        continue;
                    }
                    (a, b) => panic!("{source}: {a:?} and {b:?}"),
                };
                assert_eq!(a.as_str(), b.as_str());
                assert!(a.capture_names().eq(b.capture_names()), "{source}");
                assert_eq!(a.captures_len(), b.captures_len(), "{source}");
                // `multi_line` changes only what `^` and `$` mean.
                if lines && !source.contains(['^', '$']) {
                    continue;
                }
                for text in &texts {
                    if let Some(what) = differs(&a, &b, text) {
                        panic!("{what} of {source:?} differ in {text:?}");
                    }
                }
            }
        }
        assert_eq!(refused, 2 * 8);
    }

    /// <tyr-item id="90e8d4fb-9f9b-4184-89f0-c5371dfc144e" type="unittest">
    /// Of several rules the browser finds the same that match a text as the program, and
    /// what the size limit refuses is refused with the program's message; a list of 3,000
    /// words, which the program takes at any size, is taken too.
    /// <tyr-link type="verifies" target="55c91e06-1ba3-4448-bc84-bb2bbc67cba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn same_rules_and_limits_as_the_regex_crate() {
        let sources = [r"BUG-(\d+)", r"(?i)\bticket #\d+", r"x*$", r"\p{Greek}{2}"];
        let a = (regex::RegexSetBuilder::new(sources).size_limit(1 << 20)).build();
        let b = RegexSetBuilder::new(sources).size_limit(1 << 20).build();
        let (a, b) = (a.unwrap(), b.unwrap());
        for text in ["", "BUG-1", "Ticket #3 of BUG-2", "xx\n", "Ωμέγα", "none"] {
            let (a, b) = (a.matches(text), b.matches(text));
            assert_eq!(a.matched_any(), b.matched_any(), "{text}");
            for (i, source) in sources.iter().enumerate() {
                assert_eq!(a.matched(i), b.matched(i), "{text}: {source}");
            }
        }
        let wrong = ["a", "("];
        let a = regex::RegexSetBuilder::new(wrong).build().unwrap_err();
        let b = RegexSetBuilder::new(wrong).build().unwrap_err();
        assert_eq!(a.to_string(), b.to_string());

        let words = |n: usize| -> String {
            let words = (0..n).map(|i| format!("{:08x}", i * 7919));
            words.collect::<Vec<_>>().join("|")
        };
        for (source, taken) in [
            (r"\w{40}".to_string(), false),
            (words(2999), false),
            (words(3000), true),
            (format!("({})", words(3000)), false),
        ] {
            let a = regex::RegexBuilder::new(&source)
                .size_limit(1 << 14)
                .build();
            let b = RegexBuilder::new(&source).size_limit(1 << 14).build();
            assert_eq!(a.is_ok(), taken);
            match (a, b) {
                (Err(a), Err(b)) => assert_eq!(a.to_string(), b.to_string()),
                (Ok(a), Ok(b)) => {
                    let text = format!("x{:08x} {:08x}", 7919 * 2999, 7919 * 3000);
                    assert_eq!(differs(&a, &b, &text), None);
                }
                (a, b) => panic!("{:.40}: {a:?} and {b:?}", source),
            }
        }
    }
}
