//! Footnotes, one rule for every front end: `[^label]` in a text is numbered in the order of
//! first reference, and the notes (`[^label]: text`) are taken out of it and listed at its end.

use std::collections::HashMap;
use std::ops::Range;

/// A footnote as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Note {
    pub label: String,
    /// Its text, the indent of its further lines taken off.
    pub text: String,
    /// Its lines in the text (0-based).
    pub lines: Range<usize>,
    /// Its number, 0 until it is referenced or listed.
    pub number: usize,
}

/// The footnotes of a text, numbered while it is rendered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    notes: Vec<Note>,
    /// The first note of each label.
    by_label: HashMap<String, usize>,
    /// The notes numbered, in order: those listed already, then the others.
    order: Vec<usize>,
    listed: usize,
    /// The notes before this one have a number.
    numbered: usize,
}

/// A footnote `[^label]: text` at the start of `line`: its label and text.
pub fn footnote(line: &str) -> Option<(&str, &str)> {
    if line.len() - line.trim_start().len() > 3 {
        return None;
    }
    let rest = line.trim_start().strip_prefix("[^")?;
    let end = label_end(rest)?;
    let text = rest[end..].strip_prefix("]:")?;
    Some((&rest[..end], text.trim()))
}

/// Where the label that `rest` starts with ends, at its `]`; no space is in one.
fn label_end(rest: &str) -> Option<usize> {
    let end = rest.find(|c: char| matches!(c, ']' | '[') || c.is_whitespace())?;
    (end > 0 && rest[end..].starts_with(']')).then_some(end)
}

/// The label of the footnote reference `[^label]` that `text` starts with.
pub fn footnote_reference(text: &str) -> Option<&str> {
    let rest = text.strip_prefix("[^")?;
    Some(&rest[..label_end(rest)?])
}

/// `line` without the indent of a note's further lines: up to four spaces, or a tab.
fn within(line: &str) -> &str {
    let n = line.len() - line.trim_start_matches(' ').len();
    match line.strip_prefix('\t') {
        Some(l) => l,
        None => &line[n.min(4)..],
    }
}

impl Notes {
    /// `text` without its footnotes, those in code left there, and the footnotes.
    pub fn take(text: &str) -> (String, Notes) {
        let mut body = String::new();
        let mut out = Notes::default();
        let mut fence: Option<(char, usize)> = None;
        let mut in_note = false;
        let indented = |l: &str| l.starts_with("  ") || l.starts_with('\t');
        let lines: Vec<&str> = text.lines().collect();
        for (k, line) in lines.iter().enumerate() {
            let next = lines.get(k + 1);
            let next_goes_on = next.is_some_and(|l| indented(l) && !l.trim().is_empty());
            if let Some((c, n)) = fence {
                if let Some((c2, n2, rest)) = super::fence(line)
                    && c2 == c
                    && n2 >= n
                    && rest.is_empty()
                {
                    fence = None;
                }
            } else if in_note
                && (indented(line) && !line.trim().is_empty()
                    || line.trim().is_empty() && next_goes_on)
            {
                if let Some(note) = out.notes.last_mut() {
                    note.text.push('\n');
                    note.text.push_str(within(line));
                    note.lines.end = k + 1;
                }
                continue;
            } else if let Some((label, t)) = footnote(line) {
                let n = out.notes.len();
                out.by_label.entry(label.to_string()).or_insert(n);
                out.notes.push(Note {
                    label: label.to_string(),
                    text: t.to_string(),
                    lines: k..k + 1,
                    number: 0,
                });
                in_note = true;
                continue;
            } else {
                // What stood before and after a note is not one paragraph.
                if in_note && !line.trim().is_empty() && !body.is_empty() && !body.ends_with("\n\n")
                {
                    body.push('\n');
                }
                in_note = false;
                fence = super::fence(line).map(|(c, n, _)| (c, n));
            }
            body.push_str(line);
            body.push('\n');
        }
        (body, out)
    }

    pub fn is_empty(&self) -> bool {
        self.notes.is_empty()
    }

    /// The number of the note `label`, a new one where it is referenced for the first time;
    /// `None` when there is no such note.
    pub fn number(&mut self, label: &str) -> Option<usize> {
        let k = *self.by_label.get(label)?;
        if self.notes[k].number == 0 {
            self.order.push(k);
            self.notes[k].number = self.order.len();
        }
        Some(self.notes[k].number)
    }

    /// The next note to list, and whether it was referenced: by their numbers, those only a
    /// note listed here refers to among them, then the ones that nothing refers to.
    pub fn next_listed(&mut self) -> Option<(Note, bool)> {
        let referenced = self.listed < self.order.len();
        if !referenced {
            while self.notes.get(self.numbered)?.number > 0 {
                self.numbered += 1;
            }
            let k = self.numbered;
            self.order.push(k);
            self.notes[k].number = self.order.len();
        }
        let note = self.notes[self.order[self.listed]].clone();
        self.listed += 1;
        Some((note, referenced))
    }

    /// The note that holds the line `line` of the text.
    pub fn at_line(&self, line: usize) -> Option<&Note> {
        let k = self.notes.partition_point(|n| n.lines.end <= line);
        self.notes.get(k).filter(|n| n.lines.contains(&line))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="811deb8f-f5d0-450e-9208-acbf13a61db0" type="unittest">
    /// Footnotes are taken out of a text, with their indented lines and paragraphs, those in code
    /// left there, and numbered by their first reference; a note that only another refers to
    /// comes after it, then those without a reference; a label without a note has no number.
    /// <tyr-link type="verifies" target="18136c26-7321-408c-929d-56444739123f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn notes_are_taken_out_and_numbered() {
        let md = "A[^x], b[^y].\n[^y]: Why,\n  see[^z].\n\n  More.\nAfter.\n\n```\n[^c]: code\n```\n[^x]: X\n[^u]: Unused\n[^z]: Z\n[^x]: Again";
        let (body, mut notes) = Notes::take(md);
        assert_eq!(body, "A[^x], b[^y].\n\nAfter.\n\n```\n[^c]: code\n```\n");
        assert_eq!(notes.at_line(4).map(|n| n.label.as_str()), Some("y"));
        assert_eq!(notes.at_line(5), None);
        let numbers = ["x", "y", "x", "none"].map(|l| notes.number(l));
        assert_eq!(numbers, [Some(1), Some(2), Some(1), None]);
        let mut listed = Vec::new();
        while let Some((n, referenced)) = notes.next_listed() {
            // As a front end does that renders the note's text.
            if n.label == "y" {
                assert_eq!(n.text, "Why,\nsee[^z].\n\nMore.");
                assert_eq!(notes.number("z"), Some(3));
            }
            listed.push((n.number, n.label, referenced));
        }
        let listed: Vec<_> = listed
            .iter()
            .map(|(n, l, r)| (*n, l.as_str(), *r))
            .collect();
        assert_eq!(
            listed,
            [
                (1, "x", true),
                (2, "y", true),
                (3, "z", true),
                (4, "u", false),
                (5, "x", false)
            ]
        );
        assert_eq!(footnote_reference("[^a b]"), None);
        assert_eq!(footnote_reference("[^a]: b"), Some("a"));
        assert!(Notes::take("No note[^1].").1.is_empty());
    }
}
