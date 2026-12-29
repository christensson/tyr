//! What a text says in words: its Markdown without code, in blocks and within a line, and
//! without HTML comments, for the wording rules of `tyr check --strict`. It is read as the
//! links are, by the one reader of blocks, code and comments.

use super::Marks;
use super::links::{Piece, pieces_from};

/// The first of the characters that stand for code within a line, one for each: private ones,
/// of which there are 65,534 in this plane.
const FIRST: u32 = 0xf0000;
const MOST: usize = 0xfffe;

/// A text without its code and comments, the marks of its quotes, lists, headings and rows
/// kept. A block of code and a comment that starts a line are blank lines.
pub(crate) struct Words {
    /// Code within a line is one character ([`Words::is_code`]): part of no word, and no space,
    /// so that nothing beside it is taken for the start of a paragraph or for one phrase.
    pub text: String,
    /// That code as it is written, on one line.
    codes: Vec<String>,
}

impl Words {
    pub fn of(text: &str) -> Words {
        let mut out = Words {
            text: String::with_capacity(text.len()),
            codes: Vec::new(),
        };
        let mut at = 0;
        for p in pieces_from(text, 0) {
            out.leave_out(&text[at..p.at]);
            at = p.at + p.text.len();
            out.read(&text[p.at..at], &p);
        }
        out.leave_out(&text[at..]);
        out
    }

    /// Whether `c` stands for code within a line.
    pub fn is_code(c: char) -> bool {
        (FIRST..FIRST + MOST as u32).contains(&(c as u32))
    }

    /// `part` of the text with its code as it is written, to show it.
    pub fn as_written(&self, part: &str) -> String {
        let mut out = String::with_capacity(part.len());
        for c in part.chars() {
            match (c as u32).checked_sub(FIRST) {
                Some(n) if Words::is_code(c) && (n as usize) < self.codes.len() => {
                    out.push_str(&self.codes[n as usize]);
                }
                _ => out.push(c),
            }
        }
        out
    }

    /// What no piece holds: code, comments and blank lines. Of it only the lines stay, with the
    /// `>` of a quote, which goes on, and the `|` between two cells.
    fn leave_out(&mut self, text: &str) {
        for l in text.split_inclusive('\n') {
            if l.trim_start().starts_with('>') {
                self.text.push('>');
            } else if l == "|" {
                self.text.push('|');
            }
            if l.ends_with('\n') {
                self.text.push('\n');
            }
        }
    }

    /// A piece, `written` with the marks of its quotes and list entries.
    fn read(&mut self, written: &str, p: &Piece) {
        let text = p.text.as_str();
        if p.math || !text.contains(['`', '<']) {
            self.text.push_str(written);
            return;
        }
        let marks = Marks::of(text);
        let (mut i, mut from) = (0, 0);
        // Where no comment ends after one place, none does after a later one.
        let mut ends = true;
        while let Some(k) = text[i..].find(['\\', '`', '<']).map(|k| i + k) {
            #[cfg(test)]
            crate::growth::step();
            let rest = &text[k..];
            if rest.starts_with('\\') {
                let next = text[k + 1..].chars().next().filter(|_| !p.raw);
                i = k + 1 + next.map_or(0, char::len_utf8);
            } else if rest.starts_with('`') {
                let Some(n) = marks.code_len(k) else {
                    i = k + rest.bytes().take_while(|b| *b == b'`').count();
                    continue;
                };
                self.text.push_str(&written[from..k]);
                let c = FIRST + self.codes.len().min(MOST - 1) as u32;
                self.text.extend(char::from_u32(c));
                let code: Vec<&str> = text[k..k + n].split_whitespace().collect();
                self.codes.push(code.join(" "));
                (i, from) = (k + n, k + n);
            } else if ends && rest.starts_with("<!--") {
                // `<!-->` is a whole one.
                // One in HTML goes on to the end of that.
                let n = rest[2..].find("-->").map(|n| n + 5);
                let Some(n) = n.or(p.raw.then_some(rest.len())) else {
                    ends = false;
                    i = k + 1;
                    continue;
                };
                self.text.push_str(&written[from..k]);
                self.text.push(' ');
                (i, from) = (k + n, k + n);
            } else {
                i = k + 1;
            }
        }
        self.text.push_str(&written[from..]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of [`Words`], each code as `§`, its lines trimmed, blank ones left out.
    fn read(text: &str) -> String {
        let words = Words::of(text);
        let text: String = (words.text.chars())
            .map(|c| if Words::is_code(c) { '§' } else { c })
            .collect();
        let lines: Vec<&str> = (text.lines().map(str::trim))
            .filter(|l| !l.is_empty())
            .collect();
        lines.join("/")
    }

    /// <tyr-item id="23c7b789-3f57-4def-9290-06622e643835" type="unittest">
    /// Code, in a block or within a line, and HTML comments are left out of a text's words
    /// wherever they stand: below a line of text, in a list, in a quote, over blank lines. What
    /// only looks like them stays: a backtick or `<!--` that nothing ends, one after a
    /// backslash or in another paragraph, a fence that ended with its list entry or quote, and
    /// text far in that goes on a list entry.
    /// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
    /// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_without_code_and_comments() {
        for (text, want) in [
            // Code within a line.
            ("a `b` c", "a § c"),
            ("a ``b ` c`` d", "a § d"),
            ("a `b\nc` d", "a § d"),
            ("`b`c", "§c"),
            ("a ` b", "a ` b"),
            ("a`b c", "a`b c"),
            ("a `` b ` c", "a `` b ` c"),
            (r"a \`b\` c", r"a \`b\` c"),
            ("a`b\n\nc`d", "a`b/c`d"),
            ("- a`b\n- c`d", "- a`b/- c`d"),
            ("| a ` | b ` |", "| a ` | b ` |"),
            (
                "| a | `b` |\n|---|---|\n| c | d |",
                "| a | § |/|---|---|/| c | d |",
            ),
            // Blocks of code.
            ("a\n```\nb\n```\nc", "a/c"),
            ("a\n~~~ x\nb\n```\n~~~\nc", "a/c"),
            ("```\nb\n\n<!--\n```\nc", "c"),
            ("```a``` b\nc", "§ b/c"),
            ("a\n```\nb", "a"),
            ("a\n\n    b\n\nc", "a/c"),
            ("a\n\n\tb\n\nc", "a/c"),
            ("a\n    b", "a/b"),
            ("### T\n    b\nc", "### T/c"),
            ("- a\n\n  ```\n  b\n  ```\n\n  c", "- a/c"),
            ("- ```\n  b\n  ```\n- c", "- c"),
            ("1. a\n  ```\n  b\n  ```\n  c", "1. a/c"),
            ("- a\n\n    b", "- a/b"),
            ("- a\n\n      b", "- a"),
            ("-     a\n- b", "- b"),
            ("- a\n  - b\n\n    c", "- a/- b/c"),
            ("- ```\n  b\nc", "c"),
            ("> ```\n> b\n> ```\n> c", ">/>/>/> c"),
            ("> ```\n> b\nc", ">/>/c"),
            (">     b\n> c", ">/> c"),
            ("> a\n    b", "> a/b"),
            // Comments.
            ("a <!-- b --> c", "a   c"),
            ("a <!-- b\nb --> c", "a   c"),
            ("a <!-- b", "a <!-- b"),
            ("a <!-- b\n\nc -->", "a <!-- b/c -->"),
            ("a < b <! c <- d", "a < b <! c <- d"),
            ("a <!--> b --> c", "a   b --> c"),
            ("a `<!--` c `-->` d", "a § c § d"),
            ("<!-- ` --> a ` b", "a ` b"),
            (r"a \<!-- b --> c", r"a \<!-- b --> c"),
            ("<!-- b --> c\nd", "c/d"),
            ("<!-- b\n\n```\nb --> c\nd", "c/d"),
            ("a\n<!-- b\n\nb -->\nc", "a/c"),
            ("a\n<!-- b\n\nb", "a"),
            ("<!-- b -->\n```\nb\n```\nc", "c"),
            ("- a\n  <!-- b\n\n  b -->\n  c", "- a/c"),
            ("- a\n<!-- b\n\nb -->\nc", "- a/c"),
            ("- <!-- b --> a\n- c", "-   a/- c"),
            ("- ```\n  <!--\n  ```\n  c", "c"),
            ("- a\n  <!-- b\nc", "- a/c"),
            ("> a\n> <!-- b\n>\n> b --> c\n> d", "> a/>/>/> c/> d"),
            ("> a\n> <!-- b\nc", "> a/>/c"),
            ("> a\n<!-- b\n\nb -->\nc", "> a/c"),
            ("<div>\na <!-- b -->\n</div>", "<div>/a/</div>"),
            ("<div>\n<!-- b\n\nb -->\na", "<div>/a"),
            ("<div>\na\\<!-- b\n\nb -->", "<div>/a\\/b -->"),
            ("- a\n<!-- b -->\n    b\nc", "- a/c"),
            ("a\n<!-- b -->\n    b\nc", "a/c"),
            ("- a\n<!-- b\n\nb --> c\nd", "- a/c/d"),
            ("# a\n<!-- b\n\nb -->\nc", "# a/c"),
            ("| a |\n|---|\n<!-- b\n\nb -->\nc", "| a |/|---|/c"),
            ("| a \\", "| a \\"),
            (">     > b", ">"),
            // Quotes, lists and footnotes, one in the other.
            ("- a\n\n  ```\n  > b\n  ```\n\n  c", "- a/>/c"),
            ("- a\n  <!-- b\n  > b -->\n  c", "- a/>/c"),
            ("1. ```\n   > b\n   ```", ">"),
            ("- a\n  > ```\n  > > b\n  > ```\n  > c", "- a/>/>/>/> c"),
            ("> > ```\n> > b\n> c", ">/>/> c"),
            ("- a\n\n\tb", "- a/b"),
            ("1. a\n\n\tb", "1. a/b"),
            ("1.\ta\n\n\tb", "1.\ta/b"),
            ("- a\n\n\t\tb", "- a"),
            ("> - a\n>\n>     b", "> - a/>/>     b"),
            (
                "> 1. a\n>    - b\n>\n>      c",
                "> 1. a/>    - b/>/>      c",
            ),
            ("> - a\n>\n>       b", "> - a/>/>"),
            ("> - a\nb\n>\n>     c", "> - a/b/>/>     c"),
            ("10. > a\n\n    b", "10. > a/b"),
            ("- > - a\n\n  >     b", "- > - a/>"),
            ("- a\n  # b\n      c", "- a/# b"),
            ("- - ```\n   b", "b"),
            ("- - ```\n    b", ""),
            ("- a\n  ***\n      b", "- a/***"),
            ("- a\n\n        > b", "- a/>"),
            ("a\n    > b", "a/> b"),
            ("a\n\n\t```\n\nb", "a/b"),
            ("a:\n    - b", "a:/- b"),
            ("> a\n\t* b", "> a/* b"),
            ("[^1]: a\n\n    b\n\n\tc\n\nd", "[^1]: a/b/c/d"),
            ("[^1]: a\n\n        b", "[^1]: a"),
            ("[^1]: a\n\n    ```\n    b\n    ```\n    c", "[^1]: a/c"),
            ("[^1]: a\n\nb\n\n    c", "[^1]: a/b"),
            // The rest is as it was.
            ("764865\na\n764865\nb", "764865/a/764865/b"),
            ("a\n---\n\n***\n\n[^1]: b", "a/---/[^1]: b"),
            ("ä `ö` ü\r\nå", "ä § ü/å"),
        ] {
            assert_eq!(read(text), want, "{text:?}");
        }
        let words = Words::of("a `b c` d ``e``\n\n`f`");
        assert_eq!(words.as_written(&words.text), "a `b c` d ``e``\n\n`f`");
    }

    /// <tyr-item id="d5785295-cf3d-43b3-bbf3-27f9aab0a404" type="unittest">
    /// Backticks, comments, fences and list entries that nothing ends cost as much each in a
    /// long text as in a short one: 16 times the text is never the square of it in steps.
    /// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn code_without_an_end_costs_no_more() {
        for part in [
            "` ",
            "``` ` `` ",
            "a <!-- ",
            "a\n<!-- b -->\n",
            "a\n<!-- b\n\n-->\n",
            "- a\n<!-- b -->\n",
            "- ```\nb\n",
            "> <!--\nb\n",
            "> - a\n>\n>     b\n",
            "[^1]: a\n\n    b\n",
            "<div>\n<!-- -->\n",
            "`b` ",
            "<!-- b -->\n",
            "$$a$$\n",
        ] {
            let of = |n: usize| part.repeat(n);
            let (small, large) = (of(200), of(3200));
            let read = |text: &str| drop(Words::of(text));
            let g = crate::growth::growth(100, || read(&small), || read(&large));
            assert!(g.ratio() < crate::growth::LIMIT, "{part:?}: {g}");
        }
    }
}
