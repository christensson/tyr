//! A report that quotes tags of tyr's without holding one: Markdown in a project is read by the
//! scan, which takes a tag in a quote's code block for a real one (ADR 0008, ADR 0041).

use super::report::code::{closes, fence, marker};

/// What every tag of tyr's starts with. A closing one alone is an error of `tyr check` too.
pub(crate) const TAGS: [&str; 2] = ["<tyr-", "</tyr-"];

/// Whether `text` holds a tag of tyr's, or the start of one.
pub(crate) fn holds_tag(text: &str) -> bool {
    TAGS.iter().any(|t| text.contains(t))
}

/// `md` with no tag of tyr's in it, showing the same: a code block that quotes one is written as
/// `<pre>`, a code span as `<code>`, in which a renderer reads `&lt;`.
pub(crate) fn without_tags(md: String) -> String {
    if !holds_tag(&md) {
        return md;
    }
    let lines: Vec<&str> = md.split_inclusive('\n').collect();
    let mut out = String::with_capacity(md.len() + 256);
    let mut at = 0;
    while at < lines.len() {
        let line = lines[at].trim_end_matches('\n');
        let text = line.trim_start_matches([' ', '>']);
        let prefix = &line[..line.len() - text.len()];
        let Some((c, n)) = fence(text) else {
            out.push_str(&spans(lines[at]));
            at += 1;
            continue;
        };
        // The block's lines without the quote's markers, to its fence or the quote's end.
        let depth = prefix.matches('>').count();
        let word = &text[marker(text)..];
        let mut inner = Vec::new();
        let mut end = at + 1;
        while let Some(l) = lines.get(end).and_then(|l| unquoted(l, depth)) {
            end += 1;
            if closes(l, c, n) {
                break;
            }
            inner.push(l);
        }
        if lines[at..end].iter().any(|l| holds_tag(l)) {
            let prefix = &line[..line.len() - word.len()];
            let word = word[n..].split_whitespace().next().unwrap_or_default();
            let plain = !word.is_empty() && word.chars().all(|c| c.is_alphanumeric() || c == '-');
            match plain {
                true => out.push_str(&format!("{prefix}<pre lang=\"{word}\">\n")),
                false => out.push_str(&format!("{prefix}<pre>\n")),
            }
            // Each line where it stands, in its quote and its list.
            for (source, l) in lines[at + 1..].iter().zip(&inner) {
                let source = source.trim_end_matches(['\n', '\r']);
                let quoted = &source[..source.len() - l.len()];
                out.push_str(format!("{quoted}{}", escaped(l)).trim_end());
                out.push('\n');
            }
            // The end stands as far in as the text of the list's entry.
            let indent = " ".repeat(marker(text));
            let quoted = &line[..line.len() - text.len()];
            out.push_str(&format!("{quoted}{indent}</pre>\n"));
        } else {
            out.extend(lines[at..end].iter().copied());
        }
        at = end;
    }
    out
}

/// `line` without the markers of a quote `depth` deep, and its end; `None` outside of it.
fn unquoted(line: &str, depth: usize) -> Option<&str> {
    let mut l = line.trim_end_matches(['\n', '\r']);
    for _ in 0..depth {
        l = l.trim_start_matches(' ').strip_prefix('>')?;
        l = l.strip_prefix(' ').unwrap_or(l);
    }
    Some(l)
}

fn escaped(t: &str) -> String {
    t.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

/// A line of text, its code spans that quote a tag as `<code>`.
fn spans(line: &str) -> String {
    if !holds_tag(line) {
        return line.to_string();
    }
    let in_table = line.trim_start_matches([' ', '>']).starts_with('|');
    let run = |t: &str| t.bytes().take_while(|&b| b == b'`').count();
    let mut out = String::new();
    let mut rest = line;
    while let Some(open) = rest.find('`') {
        let n = run(&rest[open..]);
        out.push_str(&no_start(&rest[..open]));
        let after = &rest[open + n..];
        let mut close = None;
        let mut from = 0;
        while let Some(k) = after[from..].find('`') {
            let r = run(&after[from + k..]);
            if r == n {
                close = Some(from + k);
                break;
            }
            from += k + r;
        }
        let Some(close) = close else {
            out.push_str(&rest[open..open + n]);
            rest = after;
            continue;
        };
        let code = &after[..close];
        match holds_tag(code) {
            true => out.push_str(&format!("<code>{}</code>", literal(code, in_table))),
            false => out.push_str(&rest[open..open + n + close + n]),
        }
        rest = &after[close + n..];
    }
    out + &no_start(rest)
}

fn no_start(text: &str) -> String {
    text.replace(TAGS[0], "&lt;tyr-")
        .replace(TAGS[1], "&lt;/tyr-")
}

/// A span's text where Markdown is read: nothing in it formats. In a table `\|` is a `|`.
fn literal(code: &str, in_table: bool) -> String {
    let code = match in_table {
        true => code.replace("\\|", "|"),
        false => code.to_string(),
    };
    let mut out = String::new();
    for c in escaped(&code).chars() {
        match c {
            '*' | '_' | '`' | '[' | ']' | '~' | '|' | '\\' => {
                out.push_str(&format!("&#{};", c as u32))
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="ff51d13b-8882-435d-aed8-6ead8ac2462b" type="unittest">
    /// Markdown that quotes tags of tyr's shows the same without holding one: a code block in a quote
    /// becomes `<pre>` with its language, its other lines (an empty one, a `>`, a shorter fence)
    /// kept; one that the quote's end closes too; a code span becomes `<code>`, in a table with its
    /// `|`; a tag in text has its `<` escaped; and blocks and spans that quote none, and text without
    /// any, stay byte for byte.
    /// <tyr-link type="verifies" target="498ed0cd-a415-4db2-85bc-fe159730a57a"></tyr-link>
    /// </tyr-item>
    #[test]
    fn quoted_tags_are_shown_and_not_held() {
        let quote = "> A.\n>\n> ````diff\n> -<tyr-item id=\"a\" type=\"t\">\n> +a > b && c\n>\n> ```\n> > q\n> ````\n> B.\n";
        let shown = "> A.\n>\n> <pre lang=\"diff\">\n> -&lt;tyr-item id=\"a\" type=\"t\"&gt;\n> +a &gt; b &amp;&amp; c\n>\n> ```\n> &gt; q\n> </pre>\n> B.\n";
        assert_eq!(without_tags(quote.into()), shown);
        for (md, shown) in [
            (
                "> ```\n> <tyr-event/>\n\nC\n",
                "> <pre>\n> &lt;tyr-event/&gt;\n> </pre>\n\nC\n",
            ),
            (
                "~~~ a\"b\n<tyr-ref\n~~~\nC",
                "<pre>\n&lt;tyr-ref\n</pre>\nC",
            ),
            (
                "- x: `<tyr-a b_c>` and `d`\n",
                "- x: <code>&lt;tyr-a b&#95;c&gt;</code> and `d`\n",
            ),
            (
                "| `` <tyr-a \\| `b ``  | c |\n",
                "| <code> &lt;tyr-a &#124; &#96;b </code>  | c |\n",
            ),
            (
                "> - ```sh\n>   make </tyr-item>\n>   ```\n> **B**\n",
                "> - <pre lang=\"sh\">\n>   make &lt;/tyr-item&gt;\n>   </pre>\n> **B**\n",
            ),
            (
                "> 1. ```sh\n>    make\n>    ```\n> **B** </tyr-item>\n",
                "> 1. ```sh\n>    make\n>    ```\n> **B** &lt;/tyr-item>\n",
            ),
            (
                "  ```\n  <tyr-a>\n  ```\n",
                "  <pre>\n  &lt;tyr-a&gt;\n  </pre>\n",
            ),
            ("a ` <tyr-a> b\n", "a ` &lt;tyr-a> b\n"),
        ] {
            assert_eq!(without_tags(md.into()), shown);
            // What follows or stands beside and quotes none stays.
            let other = "\n> ```c\n> a < b\n> ```\n> `x < y`\n";
            let both = format!("{md}\n{other}");
            assert_eq!(without_tags(both), format!("{shown}\n{other}"));
            assert_eq!(without_tags(other.into()), other);
        }
    }
}
