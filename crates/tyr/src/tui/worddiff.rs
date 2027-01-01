//! The text of two versions compared by words, for the Log's diff pane.
//!
//! The text is split into paragraphs: each rendered line when the text is rendered (a
//! paragraph, list item, heading, quote paragraph or table row), else the lines between
//! blank lines. Paragraphs are paired by their words alone, so one only wrapped
//! differently, or spaced differently, is unchanged; within a changed pair the words are
//! compared as `tyr diff --style words` compares them.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::Line;

use tyr_core::diff::{self, Op, Options};

use super::markdown::render_unwrapped;
use super::mddiff::{chars, line_of, plain, restyle};
use crate::difftext::rows;

/// A paragraph: its lines as shown, and its words joined by one blank, which is what is
/// compared.
struct Para {
    lines: Vec<Line<'static>>,
    key: String,
}

impl Para {
    fn new(lines: Vec<Line<'static>>) -> Para {
        let text: Vec<String> = lines.iter().map(plain).collect();
        let key = text
            .iter()
            .flat_map(|l| l.split_whitespace())
            .collect::<Vec<_>>()
            .join(" ");
        Para { lines, key }
    }

    /// Its characters, a line break between its lines.
    fn chars(&self) -> Vec<(Style, char)> {
        let mut out = Vec::new();
        for (k, l) in self.lines.iter().enumerate() {
            if k > 0 {
                out.push((Style::new(), '\n'));
            }
            out.extend(chars(l));
        }
        out
    }

    fn text(&self) -> String {
        self.chars().into_iter().map(|(_, c)| c).collect()
    }
}

/// Characters as lines, broken at their line breaks.
fn lines_of(chars: Vec<(Style, char)>) -> Vec<Line<'static>> {
    chars
        .split(|(_, c)| *c == '\n')
        .map(|l| line_of(l.iter().copied()))
        .collect()
}

/// The text in paragraphs: rendered, or as written.
fn paras(text: &str, rendered: bool) -> Vec<Para> {
    if rendered {
        return render_unwrapped(text)
            .into_iter()
            .map(|l| Para::new(vec![l]))
            .collect();
    }
    let mut out = Vec::new();
    let mut run: Vec<Line<'static>> = Vec::new();
    for l in text.lines() {
        // A list item and a table row start a paragraph; a blank line and a heading are
        // one of their own.
        let t = l.trim_start();
        let alone = t.is_empty() || t.starts_with('#');
        let starts = alone || t.starts_with('|') || is_item(t);
        if starts && !run.is_empty() {
            out.push(Para::new(std::mem::take(&mut run)));
        }
        if alone {
            out.push(Para::new(vec![Line::raw(l.replace('\t', "    "))]));
        } else {
            run.push(Line::raw(l.replace('\t', "    ")));
        }
    }
    if !run.is_empty() {
        out.push(Para::new(run));
    }
    out
}

/// A Markdown list item: `- `, `* `, `+ `, `1. ` or `1) `.
fn is_item(t: &str) -> bool {
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    let rest = &t[digits..];
    if digits > 0 {
        rest.starts_with(". ") || rest.starts_with(") ")
    } else {
        ["- ", "* ", "+ "].iter().any(|m| t.starts_with(m))
    }
}

/// A row of the comparison: a paragraph of the old version, of the new one, or both.
#[derive(Debug, Clone)]
pub struct Row {
    /// The old paragraph's lines, unwrapped; the removed words marked.
    pub old: Option<Vec<Line<'static>>>,
    /// The new paragraph's lines; the added words marked.
    pub new: Option<Vec<Line<'static>>>,
    /// Both as one running text, the removed words struck through and the added ones
    /// coloured; for a changed pair only.
    pub merged: Option<Vec<Line<'static>>>,
    /// The row is a change, not a paragraph both versions show.
    pub changed: bool,
}

/// The texts compared by words, in hunks of rows with `context` unchanged paragraphs
/// around the changes; empty when no word changed.
pub fn compare(old: &str, new: &str, rendered: bool, context: usize) -> Vec<Vec<Row>> {
    let a = paras(old, rendered);
    let b = paras(new, rendered);
    let keys = |p: &[Para]| {
        p.iter()
            .map(|p| p.key.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    };
    let opts = Options {
        context,
        ignore_whitespace: false,
    };
    diff::hunks(&keys(&a), &keys(&b), &opts)
        .iter()
        .map(|h| {
            rows(&h.lines)
                .into_iter()
                .filter_map(|(l, r)| {
                    let pa = l.and_then(|d| a.get(d.old_line?.checked_sub(1)?));
                    let pb = r.and_then(|d| b.get(d.new_line?.checked_sub(1)?));
                    let equal = matches!(l, Some(l) if l.op == Op::Equal);
                    Some(match (pa, pb) {
                        (Some(pa), Some(pb)) if equal => Row {
                            old: Some(pa.lines.clone()),
                            new: Some(pb.lines.clone()),
                            merged: None,
                            changed: false,
                        },
                        (Some(pa), Some(pb)) => pair(pa, pb),
                        (Some(pa), None) => alone(pa, Op::Delete),
                        (None, Some(pb)) => alone(pb, Op::Insert),
                        (None, None) => return None,
                    })
                })
                .collect()
        })
        .collect()
}

/// A paragraph only one version has, in the diff's colour.
fn alone(p: &Para, op: Op) -> Row {
    let lines = lines_of(restyle(&p.chars(), &[], op));
    let (old, new) = if op == Op::Delete {
        (Some(lines), None)
    } else {
        (None, Some(lines))
    };
    Row {
        old,
        new,
        merged: None,
        changed: true,
    }
}

/// Which characters of `text` are in the words flagged, `flags` holding one flag a word.
fn char_flags(text: &[(Style, char)], flags: &[bool]) -> Vec<bool> {
    let mut out = Vec::with_capacity(text.len());
    let mut word = 0;
    let mut in_word = false;
    for (_, c) in text {
        if c.is_whitespace() {
            if in_word {
                word += 1;
            }
            in_word = false;
            out.push(false);
        } else {
            in_word = true;
            out.push(flags.get(word).copied().unwrap_or(false));
        }
    }
    // Blanks between two marked words on one line are marked: one run, as by lines.
    for k in 0..text.len() {
        if text[k].1 == ' ' && !out[k] {
            let before = (0..k)
                .rev()
                .find(|&j| text[j].1 != ' ')
                .is_some_and(|j| out[j]);
            let after = (k + 1..text.len())
                .find(|&j| text[j].1 != ' ')
                .is_some_and(|j| out[j]);
            if before && after {
                out[k] = true;
            }
        }
    }
    out
}

/// A changed pair: each paragraph with its own words marked, and both as one text.
fn pair(pa: &Para, pb: &Para) -> Row {
    let runs = diff::words(&pa.text(), &pb.text());
    // One flag a word, on each side: removed words of the old, added words of the new.
    let mut old_flags = Vec::new();
    let mut new_flags = Vec::new();
    for w in &runs {
        let n = w.text.split_whitespace().count();
        match w.op {
            Op::Equal => {
                old_flags.extend(std::iter::repeat_n(false, n));
                new_flags.extend(std::iter::repeat_n(false, n));
            }
            Op::Delete => old_flags.extend(std::iter::repeat_n(true, n)),
            Op::Insert => new_flags.extend(std::iter::repeat_n(true, n)),
        }
    }
    let ca = pa.chars();
    let cb = pb.chars();
    let old = lines_of(restyle(&ca, &char_flags(&ca, &old_flags), Op::Delete));
    let new = lines_of(restyle(&cb, &char_flags(&cb, &new_flags), Op::Insert));
    Row {
        old: Some(old),
        new: Some(new),
        merged: Some(lines_of(merge(&runs, &cb))),
        changed: true,
    }
}

/// The runs of a word diff as one text: kept and added words in the new paragraph's own
/// characters and styles (they spell it, from its first word on), the added ones green;
/// removed words red and struck through.
fn merge(runs: &[diff::Words], new: &[(Style, char)]) -> Vec<(Style, char)> {
    let lead = new.iter().take_while(|(_, c)| c.is_whitespace()).count();
    let mut out: Vec<(Style, char)> = new[..lead].to_vec();
    let mut at = lead;
    let gone = Style::new()
        .fg(Color::Red)
        .add_modifier(Modifier::CROSSED_OUT);
    for w in runs {
        match w.op {
            Op::Delete => {
                // The blanks after removed words and a line's indent are not struck through.
                let body = w.text.trim_end();
                let mut indent = body.starts_with(char::is_whitespace);
                out.extend(body.chars().map(|c| {
                    indent = c == '\n' || indent && c.is_whitespace();
                    (if indent { Style::new() } else { gone }, c)
                }));
                let space = &w.text[body.len()..];
                out.extend(space.chars().map(|c| (Style::new(), c)));
                // Removed words that ended the old paragraph: a blank before what follows.
                if space.is_empty() {
                    out.push((Style::new(), ' '));
                }
            }
            Op::Equal | Op::Insert => {
                for c in w.text.chars() {
                    let st = match new.get(at) {
                        Some(&(st, nc)) if nc == c => st,
                        _ => Style::new(),
                    };
                    at += 1;
                    let st = if w.op == Op::Insert && !c.is_whitespace() {
                        st.fg(Color::Green)
                    } else {
                        st
                    };
                    out.push((st, c));
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(l: &Line) -> String {
        plain(l)
    }

    fn styled(lines: &[Line], m: Modifier) -> Vec<String> {
        lines
            .iter()
            .flat_map(|l| l.spans.iter())
            .filter(|s| s.style.add_modifier.contains(m))
            .map(|s| s.content.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect()
    }

    fn changed(rows: &[Vec<Row>]) -> Vec<&Row> {
        rows.iter().flatten().filter(|r| r.changed).collect()
    }

    /// <tyr-item id="0a5a63a8-6a3b-4c39-9c0e-5b8a1f6d2e41" type="unittest">
    /// Compared by words, a paragraph only wrapped or spaced differently is unchanged.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rewrapped_is_unchanged() {
        let old = "One two three\nfour five.\n\nNext.";
        let new = "One two\nthree  four five.\n\nNext.";
        assert!(compare(old, new, false, usize::MAX).is_empty());
    }

    /// <tyr-item id="5d0f2c7e-8b14-4a9e-a3f1-6c2e9b7d4a10" type="unittest">
    /// Compared by words side by side: one changed paragraph, each side with its own line
    /// breaks and only the changed word marked, however the paragraph was re-wrapped.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn side_by_side_keeps_each_version_lines() {
        let old = "The brake shall act\nas soon as the pedal moves.";
        let new = "The brake shall act once\nthe pedal moves.";
        let r = compare(old, new, false, usize::MAX);
        let c = changed(&r);
        assert_eq!(c.len(), 1);
        let o = c[0].old.as_ref().unwrap();
        let n = c[0].new.as_ref().unwrap();
        assert_eq!(
            o.iter().map(text).collect::<Vec<_>>(),
            old.lines().collect::<Vec<_>>()
        );
        assert_eq!(
            n.iter().map(text).collect::<Vec<_>>(),
            new.lines().collect::<Vec<_>>()
        );
        assert_eq!(styled(o, Modifier::REVERSED), ["as soon as"]);
        assert_eq!(styled(n, Modifier::REVERSED), ["once"]);
    }

    /// <tyr-item id="9e3b71d4-2f6a-4c85-b0d9-1a7e4c3f8b52" type="unittest">
    /// Compared by words inline: one running text, the removed words struck through in
    /// red, the added ones green, the kept words as they are.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn inline_is_one_running_text() {
        let r = compare(
            "Apply as soon as asked.",
            "Apply once asked.",
            false,
            usize::MAX,
        );
        let c = changed(&r);
        let m = c[0].merged.as_ref().unwrap();
        assert_eq!(m.len(), 1);
        assert_eq!(text(&m[0]), "Apply as soon as once asked.");
        assert_eq!(styled(m, Modifier::CROSSED_OUT), ["as soon as"]);
        let green: Vec<String> = m[0]
            .spans
            .iter()
            .filter(|s| s.style.fg == Some(Color::Green))
            .map(|s| s.content.trim().to_string())
            .collect();
        assert_eq!(green, ["once"]);
        let apply = m[0]
            .spans
            .iter()
            .find(|s| s.content.contains("Apply"))
            .unwrap();
        assert_eq!(apply.style, Style::new());
    }

    /// <tyr-item id="cbb43184-e411-4341-bb01-a5aeceaa49bc" type="unittest">
    /// Compared by words inline, the lines removed from a paragraph stay lines of their own,
    /// at its end too; a word removed at the end of a line makes none, and one removed at the
    /// end of the text does not stick to the word before it.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn inline_keeps_removed_lines() {
        let merged = |old: &str, new: &str| {
            let r = compare(old, new, false, usize::MAX);
            let m = changed(&r)[0].merged.clone().unwrap();
            let lines = m.iter().map(|l| text(l).trim_end().to_string());
            (lines.collect::<Vec<_>>(), styled(&m, Modifier::CROSSED_OUT))
        };
        let (lines, gone) = merged("One.\nTwo is.\nThree is.\nFour.", "One.\nFour.");
        assert_eq!(lines, ["One.", "Two is.", "Three is.", "Four."]);
        assert_eq!(gone, ["Two is.", "Three is."]);
        assert_eq!(merged("One.\nTwo is.", "One.").0, ["One.", "Two is."]);
        assert_eq!(merged("One so\ntwo.", "One\ntwo.").0, ["One", "so two."]);
        let (lines, gone) = merged("It stops. Now.", "It stops.");
        assert_eq!(
            (lines, gone),
            (vec!["It stops. Now.".into()], vec!["Now.".into()])
        );
    }

    /// <tyr-item id="c47e2a90-3d5b-4f1e-8a6c-2b9d0e7f5a33" type="unittest">
    /// Compared by words rendered: a list item keeps its bullet and its bold, merged too.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rendered_keeps_markdown() {
        let r = compare(
            "- the **pedal** is pressed",
            "- the **pedal** is held",
            true,
            usize::MAX,
        );
        let c = changed(&r);
        assert_eq!(c.len(), 1);
        let m = c[0].merged.as_ref().unwrap();
        assert!(text(&m[0]).starts_with("• the pedal is"), "{m:?}");
        assert_eq!(styled(m, Modifier::BOLD), ["pedal"]);
        assert_eq!(
            styled(c[0].new.as_ref().unwrap(), Modifier::REVERSED),
            ["held"]
        );
    }

    /// <tyr-item id="b1ee1515-00dc-4585-a047-49f76a8b9663" type="unittest">
    /// Compared by words as written: each list item and heading is a paragraph of its own,
    /// so the item that changed is the one marked; removed words that ended a paragraph are
    /// set apart from the added ones.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn plain_items_and_paragraph_ends() {
        let old = "### Light\nOn when:\n- pressed;\n- braking on its own.";
        let new = "### Light\nOn when:\n- pressed;\n- braking on its own, or held.";
        let r = compare(old, new, false, usize::MAX);
        let c = changed(&r);
        assert_eq!(c.len(), 1);
        let m = c[0].merged.as_ref().unwrap();
        assert_eq!(
            text(&m[0]).trim_end(),
            "- braking on its own. own, or held."
        );
        assert_eq!(styled(m, Modifier::CROSSED_OUT), ["own."]);
        let unchanged: Vec<String> = r
            .iter()
            .flatten()
            .filter(|r| !r.changed)
            .map(|r| text(&r.new.as_ref().unwrap()[0]))
            .collect();
        assert_eq!(unchanged, ["### Light", "On when:", "- pressed;"]);
    }

    /// <tyr-item id="e81d5b26-7c49-4a03-9f2e-4d6b8a1c0e74" type="unittest">
    /// Compared by words, a paragraph added between two others is one added row, and the
    /// others are shown around it.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn added_paragraph() {
        let r = compare(
            "First.\n\nLast.",
            "First.\n\nMiddle one.\n\nLast.",
            false,
            usize::MAX,
        );
        let c = changed(&r);
        assert!(c.iter().any(
            |r| r.old.is_none() && r.new.as_ref().is_some_and(|n| text(&n[0]) == "Middle one.")
        ));
        assert!(c.iter().all(|r| r.merged.is_none()));
        let all: Vec<&Row> = r.iter().flatten().collect();
        assert!(
            all.iter()
                .any(|r| !r.changed && r.new.as_ref().is_some_and(|n| text(&n[0]) == "First."))
        );
    }
}
