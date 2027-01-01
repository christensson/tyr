//! Names in a line of Markdown read as text: the `*`, `_` and `\` of them that Markdown would
//! take for markup get a backslash, every other one stays as it is (`snake_case`, a lone `*`).
//! That is decided on the whole written line, since a mark may find its partner in another name
//! or in what tyr itself writes.

use crate::formats::title::{code_span, paired_marks, run};
use crate::markdown::address_at;

/// A line as it is written to the end of `out`, and where in it a name has such a character.
pub(super) struct Text<'a> {
    out: &'a mut String,
    from: usize,
    names: Vec<usize>,
}

impl<'a> Text<'a> {
    pub fn to(out: &'a mut String) -> Text<'a> {
        Text {
            from: out.len(),
            out,
            names: Vec::new(),
        }
    }

    pub fn push(&mut self, c: char) {
        self.out.push(c);
    }

    pub fn push_str(&mut self, t: &str) {
        self.out.push_str(t);
    }

    /// A `*`, `_` or `\` of a name.
    pub fn push_mark(&mut self, c: char) {
        self.names.push(self.out.len() - self.from);
        self.out.push(c);
    }

    /// The line is whole: its names are made text. `opens`: whether it starts a paragraph or an
    /// entry of a list, where `* ` would make a list. A line that is not read as Markdown (in
    /// `<summary>`) is left without this.
    pub fn end(self, opens: bool) {
        if self.names.is_empty() {
            return;
        }
        let line = self.out.split_off(self.from);
        let mut at = 0;
        for k in to_escape(&line, &self.names, opens) {
            self.out.push_str(&line[at..k]);
            self.out.push('\\');
            at = k;
        }
        self.out.push_str(&line[at..]);
    }
}

/// Which characters of `line` get a backslash, of those at `names`, in order.
fn to_escape(line: &str, names: &[usize], opens: bool) -> Vec<usize> {
    let b = line.as_bytes();
    // As Markdown reads the line, each character of a name that is text by then as a `:`.
    let mut read = b.to_vec();
    let mut escaped = Vec::new();
    // The `*` and `_` of names that may still be markup.
    let mut live = Vec::new();
    let mut names = names.iter().copied().peekable();
    let mut i = 0;
    while i < b.len() {
        while names.next_if(|n| *n < i).is_some() {}
        let of_name = names.peek() == Some(&i);
        let next = b.get(i + 1);
        match b[i] {
            b'\\' if of_name => {
                // Before another character it is one itself.
                if next.is_some_and(|c| c.is_ascii_punctuation() || *c == b'\n') {
                    escaped.push(i);
                }
                read[i] = b':';
            }
            b'\\' if next.is_some_and(u8::is_ascii_punctuation) => i += 1,
            // In code nothing formats, and a backslash would be seen.
            b'`' => {
                i = code_span(b, i).unwrap_or_else(|| i + run(b, i));
                continue;
            }
            b'*' | b'_' if of_name => live.push(i),
            // Nor in an address, which code hosts make a link as it stands.
            b'h' | b'w' => {
                if let Some(address) = address_at(line, i) {
                    for c in &mut read[i..i + address.len] {
                        if matches!(c, b'*' | b'_' | b'\\') {
                            *c = b'x';
                        }
                    }
                    i += address.len;
                    // What ends the sentence after it: a host would take a backslash there for
                    // a part of the address. Its partner gets one instead.
                    let ends = |c: &&u8| b"?!.,:;*_~')]}".contains(*c);
                    i += b[i..].iter().take_while(ends).count();
                    continue;
                }
            }
            _ => {}
        }
        i += 1;
    }
    if live.is_empty() {
        return escaped;
    }
    let mut text = starts_block(b, &live, opens);
    text.extend(beside_other_marks(b, &live));
    for again in [false, true] {
        for k in text.drain(..) {
            if read[k] != b':' {
                read[k] = b':';
                escaped.push(k);
            }
        }
        for start in pairs(&read) {
            let marks = start..start + run(&read, start);
            text.extend(marks.filter(|k| live.binary_search(k).is_ok()));
        }
        // With those pairs gone others were found: then none is left to find one.
        if again && !text.is_empty() {
            text.clone_from(&live);
            text.retain(|k| read[*k] != b':');
        }
    }
    escaped.extend(text);
    escaped.sort_unstable();
    escaped.dedup();
    escaped
}

/// Where the runs of `*` and `_` start that are emphasis in `line`. Newer versions of CommonMark
/// take a symbol such as `→` as punctuation and older ones as a letter: read in both ways.
fn pairs(line: &[u8]) -> Vec<usize> {
    let line = std::str::from_utf8(line).expect("only ASCII was put for ASCII");
    let mut out = paired_marks(line);
    let symbol = |c: char| !c.is_ascii() && !c.is_alphanumeric() && !c.is_whitespace();
    if line.contains(symbol) {
        let mut as_marks = String::with_capacity(line.len());
        for c in line.chars() {
            match symbol(c) {
                true => as_marks.extend((0..c.len_utf8()).map(|_| ':')),
                false => as_marks.push(c),
            }
        }
        out.extend(paired_marks(&as_marks));
    }
    // A long run is named once for each of its pairs.
    out.sort_unstable();
    out.dedup();
    out
}

/// The marks of names that would make a list or a rule where a block starts.
fn starts_block(b: &[u8], live: &[usize], opens: bool) -> Vec<usize> {
    let mut out = Vec::new();
    let mut from = 0;
    for l in b.split(|c| *c == b'\n') {
        let blank = l.iter().take_while(|c| **c == b' ').count();
        let text = &l[blank..];
        if (opens || from > 0) && live.binary_search(&(from + blank)).is_ok() {
            let entry = text[0] == b'*' && text.get(1).is_none_or(|c| *c == b' ');
            let marks = text.iter().filter(|c| **c == text[0]).count();
            let rule = marks >= 3 && text.iter().all(|c| *c == text[0] || *c == b' ');
            out.extend((entry || rule).then_some(from + blank));
        }
        from += l.len() + 1;
    }
    out
}

/// The marks of names in one run with marks that tyr wrote, whose length they would change.
fn beside_other_marks(b: &[u8], live: &[usize]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut k = 0;
    while k < live.len() {
        let of_run = (live[k..].iter().enumerate())
            .take_while(|(n, at)| **at == live[k] + n && b[**at] == b[live[k]])
            .count();
        let marks = &live[k..k + of_run];
        let (first, last) = (live[k], live[k + of_run - 1]);
        let same = |at: usize| b.get(at) == Some(&b[first]);
        if first > 0 && same(first - 1) || same(last + 1) {
            out.extend(marks);
        }
        k += of_run;
    }
    out
}

#[cfg(test)]
mod tests;
