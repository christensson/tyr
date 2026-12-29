//! What a formula, an address and a link are in a line, one rule for every front end: `$…$`, as
//! GitHub and GitLab find it, and a `$$` block (text and money, `$5 or $10`, `$HOME/bin:$PATH`,
//! are none), a bare `https://…`, `<https://…>`, and `[label](address)`.

use std::borrow::Cow;
use std::cell::OnceCell;
use std::collections::HashMap;

/// A formula in a line: its source without the dollars, and its length with them, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math<'a> {
    pub src: &'a str,
    pub len: usize,
}

/// A web or mail address in a line: its length as written, and as it is shown and opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub len: usize,
    pub shown: String,
    pub url: String,
}

/// A link `[label](url)` or, after its `!`, an image: its length from the `[`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link<'a> {
    pub label: &'a str,
    pub url: Cow<'a, str>,
    pub len: usize,
}

/// A text whose formulas, code and links are asked for place by place, as a reader of one
/// goes through it: what each needs to know of the rest is looked up once, so that many
/// marks without an end cost no more than as many with one.
pub struct Marks<'a> {
    text: &'a str,
    ticks: OnceCell<Ticks>,
    /// Where `<tyr-` and `</tyr-` stand.
    tags: OnceCell<Vec<usize>>,
    /// Each `[` with its `]`, in order.
    brackets: OnceCell<Vec<(usize, usize)>>,
}

/// The runs of backticks of a text.
#[derive(Default)]
struct Ticks {
    /// Where the runs of each length start.
    runs: HashMap<usize, Vec<usize>>,
    /// Where a backtick stands before a `$`.
    ends: Vec<usize>,
}

/// The first of `places`, which are in order, at `from` or after.
fn first_from(places: &[usize], from: usize) -> Option<usize> {
    #[cfg(test)]
    crate::growth::step();
    places.get(places.partition_point(|p| *p < from)).copied()
}

impl<'a> Marks<'a> {
    pub fn of(text: &'a str) -> Marks<'a> {
        Marks {
            text,
            ticks: OnceCell::new(),
            tags: OnceCell::new(),
            brackets: OnceCell::new(),
        }
    }

    fn ticks(&self) -> &Ticks {
        self.ticks.get_or_init(|| {
            let mut t = Ticks::default();
            let b = self.text.as_bytes();
            let mut i = 0;
            while let Some(k) = self.text[i..].find('`') {
                let start = i + k;
                let n = run(self.text, start);
                t.runs.entry(n).or_default().push(start);
                i = start + n;
                if b.get(i) == Some(&b'$') {
                    t.ends.push(i - 1);
                }
            }
            t
        })
    }

    /// Whether a tag of tyr's starts between the bytes `from` and `to`.
    fn holds_a_tag(&self, from: usize, to: usize) -> bool {
        let tags = self.tags.get_or_init(|| {
            let mut t: Vec<usize> = (self.text.match_indices("<tyr-"))
                .chain(self.text.match_indices("</tyr-"))
                .map(|(k, _)| k)
                .collect();
            t.sort_unstable();
            t
        });
        first_from(tags, from).is_some_and(|t| t < to)
    }

    /// The length of the code that starts with the backticks at byte `i`, to the end of the
    /// next run of as many; `None` where there is none.
    pub fn code_len(&self, i: usize) -> Option<usize> {
        let n = run(self.text, i);
        let end = first_from(self.ticks().runs.get(&n)?, i + n)?;
        Some(end + n - i)
    }

    /// The formula that starts at byte `i`, at a `$`. It opens where no letter, digit, `$` or
    /// `\` stands before, and closes at the next `$` without a backslash, if no letter, digit
    /// or `$` follows. A single `$` has no space on its inner side. `` $`…`$ `` (GitLab's) ends
    /// at its own end, whatever is between; `$$…$$` in a line is a formula too. None closes at
    /// a dollar in code, and none holds a tag of tyr's, which is read as one everywhere. Nor is
    /// one what two of a shell's `${A}` or `$(b)` have between them.
    pub fn math_at(&self, i: usize) -> Option<Math<'a>> {
        let text = self.text;
        let rest = text.get(i..)?;
        if !rest.starts_with('$') {
            return None;
        }
        let before = text[..i].chars().next_back();
        if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '$' | '\\')) {
            return None;
        }
        if rest.starts_with("$`") {
            let from = i + 2;
            let to = first_from(&self.ticks().ends, from).filter(|e| *e > from)?;
            return (!self.holds_a_tag(from, to)).then(|| Math {
                src: &text[from..to],
                len: to + 2 - i,
            });
        }
        let n = if rest.starts_with("$$") { 2 } else { 1 };
        let inner = &rest[n..];
        if inner.starts_with('$') || n == 1 && inner.starts_with(char::is_whitespace) {
            return None;
        }
        let end = self.closing(i + n, &rest[..n])? - i - n;
        let src = &inner[..end];
        let after = inner[end + n..].chars().next();
        // `${A}/${B}`, `$A/${B}`, `$A=$(date)`: a shell's.
        let shell = n == 1
            && (src.starts_with('(') && after == Some('(')
                || after == Some('{')
                || after == Some('(') && src.ends_with(['=', '/', ':', '-', '+', ',']));
        let open = src.trim().is_empty()
            || self.holds_a_tag(i, i + n + end)
            || n == 1 && src.ends_with(char::is_whitespace)
            || after.is_some_and(|c| c.is_alphanumeric() || c == '$')
            || shell;
        (!open).then_some(Math {
            src,
            len: end + 2 * n,
        })
    }

    /// Where `mark` first stands at `from` or after without a backslash before it, and not in
    /// code.
    fn closing(&self, from: usize, mark: &str) -> Option<usize> {
        closing(self.text, from, mark, |i| self.code_len(i))
    }

    /// Where the `]` of the `[` at byte `i` stands, brackets in code and after a backslash
    /// being text.
    pub fn bracket_end(&self, i: usize) -> Option<usize> {
        let all = self.brackets.get_or_init(|| {
            let (b, mut open, mut out) = (self.text.as_bytes(), Vec::new(), Vec::new());
            let mut k = 0;
            while k < b.len() {
                k += match b[k] {
                    b'\\' => 1,
                    b'`' => self.code_len(k).unwrap_or_else(|| run(self.text, k)) - 1,
                    b'[' => {
                        open.push(k);
                        0
                    }
                    b']' => {
                        out.extend(open.pop().map(|o| (o, k)));
                        0
                    }
                    _ => 0,
                } + 1;
            }
            out.sort_unstable();
            out
        });
        #[cfg(test)]
        crate::growth::step();
        let k = all.binary_search_by_key(&i, |(o, _)| *o).ok()?;
        Some(all[k].1)
    }

    /// The link that starts at byte `i`, at its `[`: the label up to the `]` of that one, and
    /// the address after it.
    pub fn link_at(&self, i: usize) -> Option<Link<'a>> {
        let close = self.bracket_end(i)?;
        let (url, len) = link_address(self.text[close + 1..].strip_prefix('(')?)?;
        Some(Link {
            label: &self.text[i + 1..close],
            url,
            len: close + 2 + len - i,
        })
    }
}

/// The run of backticks at byte `i` of `s`.
fn run(s: &str, i: usize) -> usize {
    s[i..].bytes().take_while(|b| *b == b'`').count()
}

/// [`Marks::math_at`] of one place alone; a loop over a text keeps one [`Marks`].
pub fn math_at(text: &str, i: usize) -> Option<Math<'_>> {
    Marks::of(text).math_at(i)
}

/// Where `mark` first stands in `s`, at `from` or after, without a backslash before it, and not
/// in what `code` gives the length of at a backtick.
fn closing(
    s: &str,
    from: usize,
    mark: &str,
    code: impl Fn(usize) -> Option<usize>,
) -> Option<usize> {
    let mut i = from;
    while let Some(c) = s[i..].chars().next() {
        #[cfg(test)]
        crate::growth::step();
        if s[i..].starts_with(mark) {
            return Some(i);
        }
        i += match c {
            '\\' => 1 + s[i + 1..].chars().next().map_or(0, char::len_utf8),
            '`' => code(i).unwrap_or_else(|| run(s, i)),
            c => c.len_utf8(),
        };
    }
    None
}

/// The bare web address at byte `i` of `text`, as GitHub and GitLab find them: from
/// `https://`, `http://` or `www.` and a name, where no letter, digit, `/`, `.`, `-` or `@`
/// stands before, up to a space, `<`, `>`, `"` or a backtick, without the punctuation that ends
/// a sentence or a closing bracket without its opening one. `www.` opens with `http://`. A
/// character after a backslash is that character, as anywhere in Markdown.
pub fn address_at(text: &str, i: usize) -> Option<Address> {
    let rest = text.get(i..)?;
    let start = (["https://", "http://", "www."].into_iter()).find(|p| rest.starts_with(p))?;
    let before = text[..i].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || "/.-@".contains(c))
        || !rest[start.len()..].starts_with(char::is_alphanumeric)
    {
        return None;
    }
    // Its characters, each with where it ends in the text.
    let mut found: Vec<(char, usize)> = Vec::new();
    let mut chars = rest.char_indices().peekable();
    while let Some((k, c)) = chars.next() {
        let c = match c {
            '\\' => match chars.next_if(|(_, n)| n.is_ascii_punctuation()) {
                Some((_, n)) => n,
                None => break,
            },
            '<' | '>' | '"' | '`' => break,
            '&' if rest[k..].starts_with("&lt;") => break,
            c if c.is_whitespace() || c.is_control() => break,
            c => c,
        };
        found.push((c, chars.peek().map_or(rest.len(), |(e, _)| *e)));
    }
    const PAIRS: [(char, char); 3] = [('(', ')'), ('[', ']'), ('{', '}')];
    let mut more = PAIRS.map(|(open, close)| {
        let count = |x: char| found.iter().filter(|(c, _)| *c == x).count();
        count(close).saturating_sub(count(open))
    });
    while let Some((c, _)) = found.last() {
        match PAIRS.iter().position(|(_, close)| close == c) {
            Some(p) if more[p] > 0 => more[p] -= 1,
            None if "?!.,:;*_~'".contains(*c) => {}
            _ => break,
        }
        found.pop();
    }
    let len = found.last()?.1;
    let shown: String = found.iter().map(|(c, _)| *c).collect();
    let www = start == "www.";
    if www && !shown[start.len()..].contains('.') {
        return None;
    }
    let url = match www {
        true => format!("http://{shown}"),
        false => shown.clone(),
    };
    Some(Address { len, shown, url })
}

/// The address in angle brackets at byte `i` of `text`, at its `<`: `<https://…>`, `<http://…>`,
/// or a mail address, `<me@example.org>`, which opens with `mailto:`.
pub fn bracketed_address(text: &str, i: usize) -> Option<Address> {
    let rest = text.get(i..)?.strip_prefix('<')?;
    let end = rest.find(|c: char| c == '>' || c == '<' || c.is_whitespace() || c.is_control())?;
    let shown = rest[..end].to_string();
    if !rest[end..].starts_with('>') {
        return None;
    }
    let web =
        (["https://", "http://"].iter()).any(|p| shown.len() > p.len() && shown.starts_with(p));
    let mail = || {
        let (who, host) = shown.split_once('@')?;
        let part = |p: &str| {
            p.starts_with(|c: char| c.is_ascii_alphanumeric())
                && p.ends_with(|c: char| c.is_ascii_alphanumeric())
                && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        };
        let named = who
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".!#$%&'*+/=?^_`{|}~-".contains(&b));
        (!who.is_empty() && named && host.split('.').all(part)).then(|| format!("mailto:{shown}"))
    };
    let url = match web {
        true => shown.clone(),
        false => mail()?,
    };
    Some(Address {
        len: end + 2,
        shown,
        url,
    })
}

/// How deep the parentheses of a link's address may be nested, as in CommonMark's own reader.
const NESTED: usize = 32;

/// A link's address in `s`, what follows its `(`, and the length up to after its `)`: in angle
/// brackets, where it may hold spaces, or up to a space, its own parentheses in pairs
/// (`x_(1).png`). A title after it is left out.
pub fn link_address(s: &str) -> Option<(Cow<'_, str>, usize)> {
    let lead = s.len() - s.trim_start().len();
    let t = &s[lead..];
    if let Some(r) = t.strip_prefix('<') {
        let mut c = r.char_indices();
        while let Some((k, ch)) = c.next() {
            match ch {
                '\\' => {
                    c.next();
                }
                '<' | '\n' => break,
                '>' => match titled(&r[k + 1..]) {
                    Some(n) => return Some((unescaped(&r[..k]), lead + 1 + k + 1 + n)),
                    None => break,
                },
                _ => {}
            }
        }
    }
    let (mut depth, mut url) = (0, None);
    let mut c = t.char_indices();
    while let Some((k, ch)) = c.next() {
        match ch {
            '\\' => {
                c.next();
            }
            '(' if depth == NESTED => return None,
            '(' => depth += 1,
            ')' if depth == 0 => {
                return Some((unescaped(url.unwrap_or(&t[..k])), lead + k + 1));
            }
            ')' => depth -= 1,
            ch if ch.is_whitespace() && url.is_none() => {
                if let Some(n) = titled(&t[k..]) {
                    return Some((unescaped(&t[..k]), lead + k + n));
                }
                url = Some(&t[..k]);
            }
            _ => {}
        }
    }
    None
}

/// The length of what may follow an address up to after the `)`: a title in quotes, or nothing.
fn titled(s: &str) -> Option<usize> {
    let mut t = s.trim_start();
    if let Some(quote) = t.chars().next().filter(|c| matches!(c, '"' | '\'')) {
        let mut c = t.char_indices().skip(1);
        loop {
            match c.next()? {
                (_, '\\') => {
                    c.next();
                }
                (k, x) if x == quote => {
                    t = t[k + 1..].trim_start();
                    break;
                }
                _ => {}
            }
        }
    }
    t.starts_with(')').then(|| s.len() - t.len() + 1)
}

/// `s` with each character after a backslash as itself, where Markdown reads one so.
pub(super) fn unescaped(s: &str) -> Cow<'_, str> {
    if !s.contains('\\') {
        return s.into();
    }
    let mut out = String::with_capacity(s.len());
    let mut c = s.chars().peekable();
    while let Some(ch) = c.next() {
        match (ch, c.next_if(|n| ch == '\\' && n.is_ascii_punctuation())) {
            (_, Some(n)) => out.push(n),
            (ch, None) => out.push(ch),
        }
    }
    out.into()
}

/// The words above a code block, of its info string: its language, and for math and diagrams
/// that it is the source, which GitHub and GitLab draw.
pub fn fence_words(info: &str) -> String {
    match info.split_whitespace().next().unwrap_or("") {
        "math" => "math (source)".to_string(),
        "mermaid" => "mermaid diagram (source; GitHub and GitLab draw it)".to_string(),
        "plantuml" => "plantuml diagram (source; GitLab draws it)".to_string(),
        _ => info.to_string(),
    }
}

/// The `$$` block that starts on line `i`: its source, and the line after it. It goes from a
/// line that starts with `$$` to the first `$$` after that, which ends its line; a blank
/// line before that, or text after it, and there is no block.
pub fn math_block(lines: &[&str], i: usize) -> Option<(String, usize)> {
    let first = lines.get(i)?;
    let open = first.trim_start_matches(' ');
    if first.len() - open.len() > 3 {
        return None;
    }
    let mut line = open.strip_prefix("$$")?;
    let mut src = Vec::new();
    for (k, next) in (i + 1..).zip(lines[i + 1..].iter().map(Some).chain([None])) {
        if let Some(end) = closing(line, 0, "$$", |_| None) {
            src.push(&line[..end]);
            let src = src.join("\n").trim().to_string();
            return (line[end + 2..].trim().is_empty() && !src.is_empty()).then_some((src, k));
        }
        src.push(line);
        line = next.filter(|l| !l.trim().is_empty())?;
    }
    None
}

/// Texts and the formulas in each, for the test of every front end that reads them.
pub const MATH_CASES: &[(&str, &[&str])] = &[
    ("the distance $d = v^2 / (2a)$ or", &["$d = v^2 / (2a)$"]),
    (r"$S = \{1, 2\}$", &[r"$S = \{1, 2\}$"]),
    (r"at $5\,\%$, no more", &[r"$5\,\%$"]),
    (r"$`t_{react} \le 150`$ ms", &[r"$`t_{react} \le 150`$"]),
    ("$`a $ b`$c", &["$`a $ b`$"]),
    ("($x$), **$y$** and $z$.", &["$x$", "$y$", "$z$"]),
    (r"$a \$ b$", &[r"$a \$ b$"]),
    ("$a*b*c$ and $a_b$", &["$a*b*c$", "$a_b$"]),
    ("in a line $$x + y$$ too", &["$$x + y$$"]),
    ("$å$ då", &["$å$"]),
    // By the rule a formula, though it was meant as money.
    ("$5 now, later 10$", &["$5 now, later 10$"]),
    ("$5 or $10", &[]),
    ("Write $x or `$`.", &[]),
    ("cost $5 in `a$` x", &[]),
    ("$a `$` b$ and $c$", &["$a `$` b$", "$c$"]),
    ("from $5, see <tyr-ref target=\"a\"/> to 10$", &[]),
    ("$<tyr-item id=\"a\">$ and $`</tyr-item>`$", &[]),
    ("US$5 to US$6", &[]),
    ("$HOME/bin:$PATH", &[]),
    ("${HOME}/bin:${PATH}", &[]),
    ("$(pwd)/$(date)", &[]),
    ("$HOME/${USER} and $A=$(date)", &[]),
    ("${}^{14}C$ and $(a+b)$ (x)", &["${}^{14}C$", "$(a+b)$"]),
    ("$x$y", &[]),
    ("$x$5", &[]),
    ("$x$$y$", &[]),
    ("a$x$", &[]),
    ("$ x $", &[]),
    ("$x $", &[]),
    (r"\$5 and x\$", &[]),
    (r"\$x$", &[]),
    ("$", &[]),
    ("$$", &[]),
    ("$$$$", &[]),
    ("$$ $$", &[]),
    ("$``$", &[]),
    ("$x", &[]),
];

/// Texts and the source of the `$$` block each starts with, and how many lines it has.
pub const BLOCK_CASES: &[(&str, Option<(&str, usize)>)] = &[
    ("$$\na = b\n$$", Some(("a = b", 3))),
    ("$$ x $$", Some(("x", 1))),
    ("$$x\n= y$$\nafter", Some(("x\n= y", 2))),
    ("   $$\n- a\n# b\n$$  \n", Some(("- a\n# b", 4))),
    ("$$\na\n\nb\n$$", None),
    ("$$x$$ is text", None),
    ("$$x$$ and $$y$$", None),
    ("$$\na", None),
    ("$$\n$$", None),
    ("$$", None),
    ("    $$\nx\n$$", None),
    ("$x$", None),
];

/// Texts and the bare or bracketed addresses in each, as shown and as opened.
pub const ADDRESS_CASES: &[(&str, &[(&str, &str)])] = &[
    (
        "See https://a.b/c. More",
        &[("https://a.b/c", "https://a.b/c")],
    ),
    (
        "https://a.b/(c) x",
        &[("https://a.b/(c)", "https://a.b/(c)")],
    ),
    ("(https://a.b/c).", &[("https://a.b/c", "https://a.b/c")]),
    (
        "(www.a.b/x_(1)), more",
        &[("www.a.b/x_(1)", "http://www.a.b/x_(1)")],
    ),
    (
        "**http://a.b** or *www.a.b*",
        &[("http://a.b", "http://a.b"), ("www.a.b", "http://www.a.b")],
    ),
    (
        "\"https://a.b/?q=1&r=2\"",
        &[("https://a.b/?q=1&r=2", "https://a.b/?q=1&r=2")],
    ),
    (
        "http://localhost:8080/x; then",
        &[("http://localhost:8080/x", "http://localhost:8080/x")],
    ),
    (
        r"https://a.b/\*x\* y",
        &[("https://a.b/*x", "https://a.b/*x")],
    ),
    (
        "https://a.b/x\\\nnext",
        &[("https://a.b/x", "https://a.b/x")],
    ),
    ("https://a.b/&lt;x", &[("https://a.b/", "https://a.b/")]),
    ("<https://a.b/c.>", &[("https://a.b/c.", "https://a.b/c.")]),
    (
        "<me@example.org>",
        &[("me@example.org", "mailto:me@example.org")],
    ),
    ("https:// x, http://, www. and www.x", &[]),
    ("xhttps://a.b, a.www.b.c, /www.a.b, @www.a.b", &[]),
    (
        "README.md, example.org, ftp://a.b, me@example.org, when",
        &[],
    ),
    (
        "<me@>, <@b.c>, <a b@c.d>, <javascript:alert(1)>, <https://>",
        &[],
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="19c4b865-f173-4a2a-ae1b-1e0b1f541dc1" type="unittest">
    /// A bare address starts with `https://`, `http://` or `www.` and a name, never inside a
    /// word, and ends before a space, a quote and the punctuation that ends a sentence, a bracket
    /// of its own kept; in angle brackets a web or a mail address is one, and nothing else, such
    /// as a script.
    /// <tyr-link type="verifies" target="bbd3e950-da7a-4ddb-b17c-029215dbca32"></tyr-link>
    /// </tyr-item>
    #[test]
    fn addresses_are_found_by_one_rule() {
        for (text, want) in ADDRESS_CASES {
            let (mut found, mut i) = (Vec::new(), 0);
            while i < text.len() {
                i += match address_at(text, i).or_else(|| bracketed_address(text, i)) {
                    Some(a) => {
                        found.push((a.shown, a.url));
                        a.len
                    }
                    None => text[i..].chars().next().map_or(1, char::len_utf8),
                };
            }
            let found: Vec<_> = (found.iter())
                .map(|(s, u)| (s.as_str(), u.as_str()))
                .collect();
            assert_eq!(found, *want, "{text}");
        }
        assert_eq!(address_at("x", 5), None);
    }

    /// <tyr-item id="6de5f76d-c927-4d7e-a91f-0fe1187ba133" type="unittest">
    /// A link's address keeps its own parentheses, and its spaces in angle brackets; a title is
    /// left out, and a character after a backslash is that character.
    /// <tyr-link type="verifies" target="316ed5a8-9c86-4e6d-8923-04d8c6fc95b8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_links_address_is_read_whole() {
        for (text, label, url, rest) in [
            (
                "[p](http://a.b/x_(1).html) z",
                "p",
                "http://a.b/x_(1).html",
                " z",
            ),
            ("[p](<my file (1.md>) z", "p", "my file (1.md", " z"),
            ("[p]( x.md \"a ) b\" ) z", "p", "x.md", " z"),
            ("[p](x.md 'it') z", "p", "x.md", " z"),
            ("[p](x.md and more) z", "p", "x.md", " z"),
            (r"[p](a\)b\_c\d) z", "p", r"a)b_c\d", " z"),
            ("[p]() z", "p", "", " z"),
            ("[a `]` \\] [b]](u) z", "a `]` \\] [b]", "u", " z"),
        ] {
            let l = Marks::of(text)
                .link_at(0)
                .unwrap_or_else(|| panic!("{text}"));
            assert_eq!(
                (l.label, &*l.url, &text[l.len..]),
                (label, url, rest),
                "{text}"
            );
        }
        for text in ["[p](x", "[p] (x)", "[p", "p](x)", "[p][x]"] {
            assert_eq!(Marks::of(text).link_at(0), None, "{text}");
        }
    }

    /// <tyr-item id="473ae33e-1307-47e2-b98e-0ce74441be11" type="unittest">
    /// Dollars, backticks, brackets and addresses that never end, or only far off, cost as much
    /// each in a long text as in a short one: 16 times the text is never the square of it in
    /// steps.
    /// <tyr-link type="verifies" target="888cb8d6-80bd-45eb-ac2d-1073be2d751d"></tyr-link>
    /// <tyr-link type="verifies" target="bbd3e950-da7a-4ddb-b17c-029215dbca32"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marks_without_an_end_cost_no_more() {
        let read = |text: &str| {
            let marks = Marks::of(text);
            let mut i = 0;
            while i < text.len() {
                let len = match text.as_bytes()[i] {
                    b'$' => marks.math_at(i).map(|m| m.len),
                    b'`' => marks.code_len(i),
                    b'[' => marks.link_at(i).map(|l| l.len),
                    b'h' | b'w' => address_at(text, i).map(|a| a.len),
                    _ => None,
                };
                crate::growth::step();
                i += len.unwrap_or_else(|| text[i..].chars().next().map_or(1, char::len_utf8));
            }
        };
        for part in [
            "$` ",
            "$`a ",
            "$a ",
            "$$a ",
            "` ",
            "$x `",
            "``` ` `` ",
            "[ ",
            "[a](",
            "[a](< ",
            "[a](b \"",
            "$`<tyr-",
            "https://a.b/) ",
            "www.a ",
            "$a `$` ",
        ] {
            // One that ends far off, too.
            for end in ["", "`$", "$"] {
                let of = |n: usize| part.repeat(n) + end;
                let (small, large) = (of(200), of(3200));
                let g = crate::growth::growth(1, || read(&small), || read(&large));
                assert!(g.ratio() < crate::growth::LIMIT, "{part:?} {end:?}: {g}");
            }
        }
    }

    /// <tyr-item id="d203475f-4cd4-4ac4-939b-137125aecd1d" type="unittest">
    /// A formula is found as on GitHub and GitLab: `$…$` with no space inside and no letter,
    /// digit or `$` outside, ``$`…`$``, `$$…$$` in a line, and a `$$` block up to the `$$` that
    /// ends a line, with no blank line in it. Prices, `$HOME/bin:$PATH` and `\$` are text.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn formulas_are_found_by_one_rule() {
        for (text, want) in MATH_CASES {
            let mut found = Vec::new();
            let mut i = 0;
            while i < text.len() {
                let n = match math_at(text, i) {
                    Some(m) => {
                        assert!(text[i..i + m.len].contains(m.src));
                        found.push(&text[i..i + m.len]);
                        m.len
                    }
                    None => text[i..].chars().next().map_or(1, char::len_utf8),
                };
                i += n;
            }
            assert_eq!(found, *want, "{text}");
        }
        for (text, want) in BLOCK_CASES {
            let lines: Vec<&str> = text.split('\n').collect();
            let found = math_block(&lines, 0);
            let want = want.map(|(src, n)| (src.to_string(), n));
            assert_eq!(found, want, "{text}");
        }
        assert_eq!(math_at("x", 5), None);
        assert_eq!(math_block(&[], 0), None);
    }
}
