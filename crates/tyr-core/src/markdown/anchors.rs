//! The anchors of a Markdown text: every one that GitHub, GitLab or an earlier tyr gives to a
//! heading, and those the text writes itself (`<a id="x">`, `## Title {#x}`). One list for the
//! links both UIs follow, for what a rename breaks and for the check of links that lead
//! nowhere. Where the hosts differ or a rule is not certain it holds both: a link that may
//! work is never called broken.

use std::collections::{BTreeSet, HashMap};
use std::sync::LazyLock;

use regex::Regex;

use super::links::{entities, html_tag, of_pieces, pieces, without_code};
use super::{Written, heading, heading_lines, percent_decoded};
use crate::model::AnchorStyle;

/// The anchors of a text.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Anchors {
    /// Each as it is compared ([`compared`]), with the 0-based line it stands on.
    lines: HashMap<String, usize>,
    /// Those to offer in the place of one that is not there, as they are written.
    names: Vec<String>,
    /// A template completes the text (`{% include … %}`), so it may have others.
    open: bool,
    /// It has footnotes, whose anchors each host names its own way.
    notes: bool,
}

static EXPLICIT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{:?[^{}\n]*#([^\s{}]+)[^{}\n]*\}").expect("valid regex"));
static MARKUP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)<!--.*?-->|</?[a-zA-Z](?:[^<>"']|"[^"]*"|'[^']*')*>"#).expect("valid regex")
});
static SHORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r":[a-zA-Z0-9_+-]+:").expect("valid regex"));
static PICTURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"!\[[^\[\]]*\](?:\([^()\n]*\)|\[[^\[\]]*\])?").expect("valid regex")
});
static ENTITY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"&[a-zA-Z][a-zA-Z0-9]*;").expect("valid regex"));
/// What stands for something shown that has no text: no part of an anchor, but the spaces beside
/// it are.
const SHOWN: &str = "\u{1f680}";
static REFERENCE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(\[[^\[\]]*\])\[[^\[\]]*\]").expect("valid regex"));
static HTML_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<h[1-6]\b[^>]*>(.*?)</h[1-6]>").expect("valid regex"));
static TERM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<dt\b[^>]*>(.*?)</dt>").expect("valid regex"));
/// What a site's generator or an editor's tool puts other text in the place of.
static TEMPLATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?im)\{%|\{\{|^\s*-+8<-+|<!--\s*#?include|\{![^!\n]+!\}|\[!include|^\s*!include|^:::+\s*\{?(?:include|auto)|^import\s.+\sfrom\s+['\x22]|^\s*<%|\[\[_?include")
        .expect("valid regex")
});
static PLACE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^L\d+(?:C\d+)?(?:-L?\d+(?:C\d+)?)?$").expect("valid regex"));

/// An anchor as it is compared: in lower case, runs of `-` as one, without what one host keeps
/// and another leaves out: signs, marks of other scripts and characters without a width.
fn compared(anchor: &str) -> String {
    let anchor = anchor.strip_prefix("user-content-").unwrap_or(anchor);
    let mut out = String::with_capacity(anchor.len());
    for c in anchor.chars().flat_map(char::to_lowercase) {
        let kept = c.is_ascii() || c.is_alphabetic();
        if kept && !(c == '-' && out.ends_with('-')) {
            out.push(c);
        }
    }
    out
}

/// Whether `anchor`, of a link, names a place that is no anchor of the text: lines (`#L10-L20`),
/// words (`#:~:text=`), a page's own state (`#/x`), or what a template fills in.
pub(crate) fn is_place(anchor: &str) -> bool {
    PLACE.is_match(anchor)
        || anchor.contains(":~:")
        || anchor.starts_with(['/', '!'])
        || anchor.contains(['{', '}'])
        || anchor.eq_ignore_ascii_case("top")
}

/// The texts a heading may be read as, from which a host makes its anchor.
fn readings(title: &str) -> BTreeSet<String> {
    let plain = entities(title);
    let mut all = vec![plain.clone()];
    let more = |all: &mut Vec<String>, f: &dyn Fn(&str) -> String| {
        let new: Vec<String> = all
            .iter()
            .map(|t| f(t))
            .filter(|t| !all.contains(t))
            .collect();
        all.extend(new);
    };
    // Pictures first, which may be the label of a link.
    if plain.contains("![") {
        more(&mut all, &|t| PICTURE.replace_all(t, SHOWN).into_owned());
    }
    if plain.contains('<') {
        more(&mut all, &|t| MARKUP.replace_all(t, "").into_owned());
        more(&mut all, &|t| MARKUP.replace_all(t, SHOWN).into_owned());
    }
    if plain.contains('&') {
        // A sign, as nearly every one not known by its name is.
        more(&mut all, &|t| ENTITY.replace_all(t, SHOWN).into_owned());
    }
    if plain.contains("][") {
        more(&mut all, &|t| REFERENCE.replace_all(t, "$1").into_owned());
    }
    if plain.contains('{') {
        more(&mut all, &|t| EXPLICIT.replace_all(t, "").into_owned());
    }
    if plain.contains(':') {
        more(&mut all, &|t| SHORT.replace_all(t, "").into_owned());
    }
    (all.iter())
        .flat_map(|t| [crate::formats::clean_title(t), t.clone()])
        .map(|t| compared(&crate::refs::slug(&t.replace('`', ""), AnchorStyle::Github)))
        .collect()
}

/// The underlined headings of a piece in a list or a quote, whose lines stand further in than
/// those of the text: the line of each in the piece, and its words.
fn underlined(piece: &str) -> impl Iterator<Item = (usize, String)> {
    let mut above: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for (k, l) in piece.lines().map(str::trim).enumerate() {
        if super::setext_underline(l).is_some() && !above.is_empty() {
            out.push((k - above.len(), above.join(" ")));
            above.clear();
        } else if l.is_empty() {
            above.clear();
        } else {
            above.push(l);
        }
    }
    out.into_iter()
}

impl Anchors {
    /// The anchors of `text`; those to offer in the style `style`.
    pub fn of(text: &str, style: AnchorStyle) -> Anchors {
        Anchors::with_links(text, style).0
    }

    /// [`Anchors::of`], with the links of the text, whose reading they share.
    pub(crate) fn with_links(text: &str, style: AnchorStyle) -> (Anchors, Vec<Written>) {
        let mut out = Anchors::default();
        // The mark some editors put first is no text of the first heading. The columns are
        // counted without it too.
        let bom = "\u{feff}";
        let mut blanked = super::without_own(text);
        if blanked.starts_with(bom) && super::front_matter_lines(text) == 0 {
            blanked.to_mut().replace_range(..bom.len(), "   ");
        }
        let bare = text.strip_prefix(bom).unwrap_or(text);
        let pieces = pieces(&blanked);
        let starts: Vec<usize> = std::iter::once(0)
            .chain(text.match_indices('\n').map(|(k, _)| k + 1))
            .collect();
        let line = |at: usize| starts.partition_point(|s| *s <= at) - 1;
        // The headings first, as the hosts number them: these win.
        let read = heading_lines(bare);
        for (k, a) in crate::refs::anchors_of(&read, style) {
            out.add(&a, k);
            if !a.is_empty() {
                out.names.push(a);
            }
        }
        let github = match style {
            AnchorStyle::Github => Vec::new(),
            _ => crate::refs::anchors_of(&read, AnchorStyle::Github),
        };
        for (k, a) in (github.into_iter()).chain(crate::refs::earlier_anchors_of(&read)) {
            out.add(&a, k);
        }
        // Without tags of tyr there is nothing blanked in them.
        let own = matches!(blanked, std::borrow::Cow::Owned(_)).then(|| heading_lines(&blanked));
        let mut headings: Vec<(usize, String)> = (own.unwrap_or(read).into_iter())
            .map(|(k, _, t)| (k, t.into_owned()))
            .collect();
        for p in &pieces {
            #[cfg(test)]
            crate::growth::step();
            let t = &*match p.raw {
                true => p.text.as_str().into(),
                false => without_code(&p.text),
            };
            if p.nested
                && let Some((_, h)) = heading(t.trim())
            {
                // With the code in it, whose words are in the anchor.
                let whole = heading(p.text.trim()).map_or(h, |(_, h)| h);
                headings.push((line(p.at), whole.to_string()));
            }
            if p.nested {
                headings.extend(underlined(&p.text).map(|(k, t)| (line(p.at) + k, t)));
            }
            if t.contains('<') {
                out.html(t, p.at, &line, &mut headings);
            }
            if t.contains('{') {
                for c in EXPLICIT.captures_iter(t) {
                    let id = c.get(1).expect("a group that always matches");
                    out.add(id.as_str(), line(p.at + id.start()));
                    out.names.push(id.as_str().to_string());
                }
            }
            // The terms of a list of descriptions: `Term`, and below it `: what it is`.
            let mut before: Option<&str> = None;
            for (k, l) in t.lines().enumerate() {
                if l.trim_start().starts_with(": ")
                    && let Some(term) = before
                {
                    headings.push((line(p.at) + k - 1, term.trim().to_string()));
                }
                before = Some(l);
            }
            out.open |= TEMPLATE.is_match(t);
            out.notes |= t.contains("[^");
        }
        // The same headings again by every reading, equal ones numbered up to how many there
        // are, whatever another one took of the numbers.
        headings.sort();
        let mut count: HashMap<String, usize> = HashMap::new();
        for (k, title) in &headings {
            for base in readings(title) {
                let n = count.entry(base.clone()).or_default();
                if *n > 0 {
                    out.add(&format!("{base}-{n}"), *k);
                } else {
                    out.add(&base, *k);
                }
                *n += 1;
            }
        }
        let links = of_pieces(text, &pieces);
        (out, links)
    }

    fn add(&mut self, anchor: &str, line: usize) {
        let a = compared(anchor);
        if !a.is_empty() {
            self.lines.entry(a).or_insert(line);
        }
    }

    /// The anchors that the HTML of a piece writes, and the headings and terms in it.
    fn html(
        &mut self,
        t: &str,
        at: usize,
        line: &dyn Fn(usize) -> usize,
        headings: &mut Vec<(usize, String)>,
    ) {
        for found in [&HTML_HEADING, &TERM] {
            for c in found.captures_iter(t) {
                let h = c.get(1).expect("a group that always matches");
                headings.push((line(at + h.start()), h.as_str().trim().to_string()));
            }
        }
        let mut i = 0;
        while let Some(k) = t[i..].find('<').map(|k| i + k) {
            if t[k..].starts_with("<!--") {
                i = t[k..].find("-->").map_or(t.len(), |e| k + e + 3);
                continue;
            }
            let Some(tag) = html_tag(t, k) else {
                i = k + 1;
                continue;
            };
            for (name, value) in &tag.attributes {
                if name.eq_ignore_ascii_case("id") || name.eq_ignore_ascii_case("name") {
                    let id = entities(&t[value.clone()]);
                    self.add(&id, line(at + k));
                    self.names.push(id);
                }
            }
            i = k + tag.len;
        }
    }

    /// The 0-based line where `anchor`, as a link writes it after its `#`, leads.
    pub fn line(&self, anchor: &str) -> Option<usize> {
        self.lines
            .get(&compared(&percent_decoded(anchor)))
            .or_else(|| self.lines.get(&compared(anchor)))
            .copied()
    }

    /// Whether a link to `anchor` may lead somewhere: `false` only where no host and no rule
    /// known here gives the text that anchor.
    pub(crate) fn may_have(&self, anchor: &str) -> bool {
        self.open
            || is_place(anchor)
            || self.line(anchor).is_some()
            || self.notes && compared(anchor).starts_with("fn")
    }

    /// The anchors to offer, as they are written, in order: a change of them can break a link.
    pub(crate) fn written(self) -> impl Iterator<Item = String> {
        self.names.into_iter()
    }

    /// The lines anchors stand on, in order, each once.
    pub(crate) fn places(&self) -> Vec<usize> {
        let all: BTreeSet<usize> = self.lines.values().copied().collect();
        all.into_iter().collect()
    }

    /// The anchor probably meant by `anchor`: the nearest one ([`crate::diagnostic::did_you_mean`]).
    /// Never one with another number, which is as probably another thing (`step-1`, `step-2`),
    /// and none of a text with very many: each link would be compared with all of them.
    pub(crate) fn near(&self, anchor: &str) -> Option<&str> {
        if self.names.len() > 2000 {
            return None;
        }
        let anchor = percent_decoded(anchor);
        let digits = |s: &str| s.chars().filter(char::is_ascii_digit).collect::<String>();
        let own = digits(&anchor);
        let all: Vec<&str> = (self.names.iter())
            .map(String::as_str)
            .filter(|n| digits(n) == own)
            .collect();
        crate::diagnostic::did_you_mean(&anchor, &all)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The 0-based line of `anchor` in `text`, for text whose anchors are read as GitHub's.
    fn at(text: &str, anchor: &str) -> Option<usize> {
        Anchors::of(text, AnchorStyle::Github).line(anchor)
    }

    /// <tyr-item id="4b0f6c5e-7a43-4f0c-9d5b-0a5f3a1f7c21" type="unittest">
    /// A text has every anchor that GitHub or GitLab gives its headings and that it writes
    /// itself: `id` and `name` of HTML, `{#id}` after a heading, headings in HTML, in lists and in
    /// quotes, with emoji codes, other scripts and links, equal ones numbered. None in code or in
    /// a comment, and none that nobody makes.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_of_a_text() {
        for (heading, anchors) in [
            (
                "## <a name=\"old-name\"></a>New name",
                &["old-name", "new-name"][..],
            ),
            (
                "<a id='Own'></a>\n\n## Two",
                &["own", "Own", "two", "user-content-own"],
            ),
            (
                "<h2 align=\"center\">The &amp; title</h2>",
                &["the--title", "the-title"],
            ),
            ("<div id=\"box\">\n<b>x</b></div>", &["box"]),
            (
                "## Set up {#install}",
                &["install", "set-up", "set-up-install"],
            ),
            ("## Set up {: #install .wide }", &["install", "set-up"]),
            ("## See [the guide](x.md)", &["see-the-guide"]),
            ("## See [the guide][g]", &["see-the-guide"]),
            ("## :rocket: Start", &["rocket-start", "start"]),
            ("## \u{1f680} Start", &["-start"]),
            (
                "## Grüße an Ångström",
                &["grüße-an-ångström", "gr%C3%BC%C3%9Fe-an-%C3%85ngstr%C3%B6m"],
            ),
            ("## 安装 (Linux)", &["安装-linux"]),
            ("## A & B", &["a--b", "a-b"]),
            ("## `code` and *more*", &["code-and-more"]),
            ("- ## In a list", &["in-a-list"]),
            ("> ## In a quote", &["in-a-quote"]),
            ("> [!NOTE]\n> ### In an alert", &["in-an-alert"]),
            ("Term\n: What it is", &["term"]),
            ("Under\n===", &["under"]),
            ("> In quote\n> ===", &["in-quote"]),
            ("- Entry\n  ---", &["entry"]),
            ("## Build ![CI](b.svg)", &["build-", "build-ci"]),
            ("## Build [![CI](b.svg)](http://x.org)", &["build-"]),
            ("## A ![pic][p] there", &["a--there"]),
            ("## <img src=\"a.png\" alt=\"x\"> Logo", &["-logo", "logo"]),
            ("## Foo &mdash; bar", &["foo--bar"]),
            ("## Foo&nbsp;bar", &["foobar"]),
            ("## &copy; Copy &amp; b", &["-copy--b"]),
            ("## Caf&eacute;", &["café"]),
        ] {
            let text = format!("# T\n\n{heading}\n\nEnd.\n");
            for a in anchors {
                assert!(at(&text, a).is_some_and(|l| l >= 2), "{heading}: {a}");
            }
            assert_eq!(at(&text, "nowhere"), None, "{heading}");
        }
        let equal = "# T\n\n## A\n\n## A\n\n## A-1\n\n## a\n";
        for (a, line) in [("a", 2), ("a-1", 4), ("a-1-1", 6), ("a-2", 8)] {
            assert_eq!(at(equal, a), Some(line), "{a}");
        }
        assert_eq!(at(equal, "a-4"), None);
        for no in [
            "```html\n<a id=\"x\"></a>\n## x\n```",
            "<!-- <a id=\"x\"></a> -->",
            "<!--\n## x\n-->",
            "`<a id=\"x\">`",
            "See `{#x}`.",
        ] {
            let text = format!("# T\n\n{no}\n");
            assert_eq!(at(&text, "x"), None, "{no}");
            assert!(
                !Anchors::of(&text, AnchorStyle::Github).may_have("x"),
                "{no}"
            );
        }
    }

    /// <tyr-item id="0d2a1b7c-58a5-4c39-8f0e-6b1f2f9f4a3d" type="unittest">
    /// Where a text's anchors cannot all be known, no anchor is missing: a template completes it,
    /// or the link names a footnote, a line or the page itself. A near anchor is offered, but
    /// never one with another number.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_in_doubt() {
        let of = |t: &str| Anchors::of(t, AnchorStyle::Github);
        for template in [
            "{% include 'x.md' %}",
            "{{ content }}",
            "--8<-- \"x.md\"",
            "[!INCLUDE [x](x.md)]",
            "<!-- #include x.md -->",
            "<!--#include file=\"x.md\" -->",
            "{!x.md!}",
            "import X from './x.mdx'",
        ] {
            assert!(
                of(&format!("# T\n\n{template}\n")).may_have("x"),
                "{template}"
            );
        }
        assert!(!of("# T\n\nWrite `{{ x }}`.\n").may_have("x"));
        assert!(of("# T\n\nA[^1].\n\n[^1]: Note.\n").may_have("fn1"));
        assert!(!of("# T\n").may_have("fn1"));
        for place in [
            "L10",
            "L10-L20",
            "L3C1-L4C2",
            ":~:text=x",
            "/route",
            "!x",
            "{{x}}",
            "top",
        ] {
            assert!(of("# T\n").may_have(place), "{place}");
        }
        let steps = of("# T\n\n## Step 1\n\n## Installation\n");
        assert_eq!(steps.near("instalation"), Some("installation"));
        assert_eq!(steps.near("step-2"), None);
    }

    /// <tyr-item id="c6a7fb58-2d0e-4f47-9a64-3f3f7d1c0b92" type="unittest">
    /// Reading the anchors and links of a text costs in proportion to its length, also for equal
    /// headings, unclosed brackets and tags, and definitions.
    /// <tyr-link type="verifies" target="95aeaba3-f424-4501-b362-0b58be4696c7"></tyr-link>
    /// </tyr-item>
    #[test]
    fn anchors_cost_in_proportion() {
        for one in [
            "## Equal\n\n",
            "[a](b.md) ",
            "[ [a][b ",
            "<a <b ",
            "[a]: b.md\n[a]\n\n",
            "- ## x\n  > y\n",
            "| a | b |\n",
        ] {
            let read = |n: usize| {
                let text = one.repeat(n);
                move || drop(Anchors::with_links(&text, AnchorStyle::Github))
            };
            let g = crate::growth::growth(1, read(50), read(800));
            assert!(g.ratio() < crate::growth::LIMIT, "{one:?}: {g}");
        }
    }
}
