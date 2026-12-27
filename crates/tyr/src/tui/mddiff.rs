//! The text of two versions compared as rendered (Markdown), for the Log's diff pane.
//!
//! Both versions are rendered without wrapping, so that a paragraph is one line; the
//! lines are compared as text, as `tyr diff` compares the text as written; then each line
//! keeps its Markdown styles, takes the diff's colours where it changed, and is wrapped to
//! the column it is shown in.

use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use tyr_core::diff::{self, Op, Options};

use super::markdown::render_unwrapped;
use crate::difftext::{fitting, pieces, rows};

/// A row of the comparison: the old line, the new line, or both; unwrapped and styled.
#[derive(Debug, Clone)]
pub struct Row {
    pub old: Option<Line<'static>>,
    pub new: Option<Line<'static>>,
    /// The row is a change, not a line both versions show.
    pub changed: bool,
}

/// The rendered texts compared, in hunks of rows; empty when they show the same.
pub fn compare(old: &str, new: &str, opts: &Options) -> Vec<Vec<Row>> {
    let a = render_unwrapped(old);
    let b = render_unwrapped(new);
    let text = |lines: &[Line]| lines.iter().map(plain).collect::<Vec<String>>().join("\n");
    diff::hunks(&text(&a), &text(&b), opts)
        .iter()
        .map(|h| {
            rows(&h.lines)
                .into_iter()
                .map(|(l, r)| {
                    let changed = !matches!((l, r), (Some(l), Some(_)) if l.op == Op::Equal);
                    let side =
                        |d: Option<&diff::Line>, from: &[Line<'static>], at: Option<usize>| {
                            let d = d?;
                            let src = from.get(at?.checked_sub(1)?)?;
                            Some(if changed {
                                marked(src, &pieces(d), d.op)
                            } else {
                                src.clone()
                            })
                        };
                    Row {
                        old: side(l, &a, l.and_then(|d| d.old_line)),
                        new: side(r, &b, r.and_then(|d| d.new_line)),
                        changed,
                    }
                })
                .collect()
        })
        .collect()
}

/// The text of a line, without its styles.
pub(super) fn plain(l: &Line) -> String {
    l.spans.iter().map(|s| s.content.as_ref()).collect()
}

/// The diff's colour for a removed or an added line.
pub(super) fn colour(op: Op) -> Option<Color> {
    match op {
        Op::Equal => None,
        Op::Delete => Some(Color::Red),
        Op::Insert => Some(Color::Green),
    }
}

/// A line's characters, each with its style.
pub(super) fn chars(line: &Line<'static>) -> Vec<(Style, char)> {
    line.spans
        .iter()
        .flat_map(|s| s.content.chars().map(move |c| (s.style, c)))
        .collect()
}

/// Styled characters as one line, runs of one style in one span.
pub(super) fn line_of(chars: impl IntoIterator<Item = (Style, char)>) -> Line<'static> {
    let mut spans: Vec<Span<'static>> = Vec::new();
    for (st, c) in chars {
        match spans.last_mut() {
            Some(s) if s.style == st => s.content.to_mut().push(c),
            _ => spans.push(Span::styled(c.to_string(), st)),
        }
    }
    Line::from(spans)
}

/// Characters as removed or added: their Markdown modifiers kept, the diff's colour as
/// their foreground, and those flagged reversed.
pub(super) fn restyle(chars: &[(Style, char)], flags: &[bool], op: Op) -> Vec<(Style, char)> {
    chars
        .iter()
        .enumerate()
        .map(|(k, &(style, c))| {
            let mut st = style;
            if let Some(fg) = colour(op) {
                st = st.fg(fg);
            }
            if flags.get(k).copied().unwrap_or(false) {
                st = st.add_modifier(Modifier::REVERSED);
            }
            (st, c)
        })
        .collect()
}

/// Line `src` as removed or added, the changed words of `pieces` reversed.
fn marked(src: &Line<'static>, pieces: &[(bool, String)], op: Op) -> Line<'static> {
    let chars = chars(src);
    // Which characters changed; when the pieces do not spell the line, none are marked.
    let spelt: String = pieces.iter().map(|(_, t)| t.as_str()).collect();
    let flags: Vec<bool> = if spelt.chars().eq(chars.iter().map(|(_, c)| *c)) {
        pieces
            .iter()
            .flat_map(|(changed, t)| t.chars().map(move |_| *changed))
            .collect()
    } else {
        Vec::new()
    };
    line_of(restyle(&chars, &flags, op))
}

/// What starts the rows after the first when `line` is wrapped: its indent and quote bar,
/// with a list bullet or number (rendered, or as written) turned into blanks.
fn continuation(line: &Line<'static>) -> Vec<Span<'static>> {
    let text = plain(line);
    let mut keep = 0;
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    // The indent and bars.
    while let Some(&c) = chars.peek() {
        if c == ' ' || c == '▎' || c == '│' {
            out.push(c);
            keep += 1;
            chars.next();
        } else {
            break;
        }
    }
    // A bullet, a task box or a number, and the blank after it.
    let rest: String = chars.clone().collect();
    let marker = rest.split(' ').next().unwrap_or("");
    let is_marker = ["•", "◦", "▪", "☐", "☑", "-", "*", "+", "~"].contains(&marker)
        || (marker.len() > 1
            && marker.ends_with(['.', ')'])
            && marker[..marker.len() - 1]
                .chars()
                .all(|c| c.is_ascii_digit()));
    if is_marker && rest.len() > marker.len() {
        out.push_str(&" ".repeat(marker.chars().count() + 1));
    }
    // The prefix in the line's own styles, bullets blanked.
    let mut spans = Vec::new();
    let mut taken = 0;
    for s in &line.spans {
        if taken >= keep {
            break;
        }
        let n = s.content.chars().count().min(keep - taken);
        spans.push(Span::styled(
            s.content.chars().take(n).collect::<String>(),
            s.style,
        ));
        taken += n;
    }
    let blanks = out.chars().count() - keep;
    if blanks > 0 {
        spans.push(Span::raw(" ".repeat(blanks)));
    }
    spans
}

/// Line `line` in rows of at most `width` columns, broken at a blank where there is one,
/// its blanks kept (tables and code stay aligned), later rows starting as [`continuation`]
/// says.
pub fn wrap(line: &Line<'static>, width: usize) -> Vec<Line<'static>> {
    let width = width.max(4);
    let chars: Vec<(Style, char)> = line
        .spans
        .iter()
        .flat_map(|s| s.content.chars().map(move |c| (s.style, c)))
        .collect();
    if fitting(&chars, width) == chars.len() {
        return vec![line.clone()];
    }
    let lead = continuation(line);
    let lead_w: usize = lead.iter().map(|s| s.content.chars().count()).sum();
    // A continuation that leaves no room is dropped.
    let lead = if lead_w + 4 > width { Vec::new() } else { lead };
    let lead_w: usize = lead.iter().map(|s| s.content.chars().count()).sum();
    // The blank after a bullet is no place to break: the text starts beside it.
    let marker: usize = lead.iter().map(|s| s.content.chars().count()).sum();
    let mut out = Vec::new();
    let mut at = 0;
    let mut first = true;
    while at < chars.len() {
        let room = if first { width } else { width - lead_w };
        let fits = at + fitting(&chars[at..], room);
        let end = if fits == chars.len() {
            fits
        } else {
            // The last blank that fits, else a cut.
            (at + 1..=fits)
                .rev()
                .find(|&k| chars[k].1 == ' ' && (!first || k >= marker))
                .unwrap_or(fits)
        };
        let mut spans: Vec<Span<'static>> = if first { Vec::new() } else { lead.clone() };
        for &(st, c) in &chars[at..end] {
            match spans.last_mut() {
                Some(s) if s.style == st => s.content.to_mut().push(c),
                _ => spans.push(Span::styled(c.to_string(), st)),
            }
        }
        out.push(Line::from(spans));
        at = end;
        // The blank the row was broken at starts no row.
        if at < chars.len() && chars[at].1 == ' ' {
            at += 1;
        }
        first = false;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn whole() -> Options {
        Options {
            context: usize::MAX,
            ignore_whitespace: false,
        }
    }

    fn changed(rows: &[Vec<Row>]) -> Vec<&Row> {
        rows.iter().flatten().filter(|r| r.changed).collect()
    }

    fn reversed(l: &Line) -> Vec<String> {
        l.spans
            .iter()
            .filter(|s| s.style.add_modifier.contains(Modifier::REVERSED))
            .map(|s| s.content.trim().to_string())
            .collect()
    }

    /// <tyr-item id="55d821d0-a5b7-459c-a2c4-d8a39c6f7f4b" type="unittest">
    /// A rendered diff of a heading: no Markdown syntax, the heading's style kept under the
    /// diff's colour, only the changed word marked.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn heading_compared_as_shown() {
        let r = compare(
            "### Brake on press\n\nText.",
            "### Brake on pedal press\n\nText.",
            &whole(),
        );
        let c = changed(&r);
        assert_eq!(c.len(), 1);
        let new = c[0].new.as_ref().unwrap();
        assert!(!plain(new).contains('#'), "{new:?}");
        assert_eq!(reversed(new), ["pedal"]);
        // The heading's boldness kept, in the diff's colour.
        let s = new
            .spans
            .iter()
            .find(|s| s.content.contains("Brake"))
            .unwrap();
        assert!(s.style.add_modifier.contains(Modifier::BOLD));
        assert_eq!(s.style.fg, Some(Color::Green));
    }

    /// <tyr-item id="6782a570-8c84-45d8-8bec-1f0c259529ee" type="unittest">
    /// A word changed in a long paragraph: one changed row, compared before wrapping, so
    /// that after wrapping only the row holding the word is marked.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_paragraph_is_compared_before_it_is_wrapped() {
        let long = "word ".repeat(40);
        let old = format!("The first {long}end.");
        let new = format!("The second {long}end.");
        let r = compare(&old, &new, &whole());
        let c = changed(&r);
        assert_eq!(c.len(), 1, "one paragraph, one row");
        assert_eq!(reversed(c[0].old.as_ref().unwrap()), ["first"]);
        let rows = wrap(c[0].new.as_ref().unwrap(), 40);
        assert!(rows.len() > 4);
        let marked: Vec<usize> = rows
            .iter()
            .enumerate()
            .filter(|(_, l)| !reversed(l).is_empty())
            .map(|(k, _)| k)
            .collect();
        assert_eq!(marked, [0], "only the row holding the word");
        assert!(rows.iter().all(|l| l.width() <= 40));
    }

    /// <tyr-item id="7cf7c11f-d02e-4821-bfd2-53509cfce533" type="unittest">
    /// A list item added in a rendered diff: its bullet, and a hanging indent on the rows
    /// it wraps to.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn list_items_keep_bullet_and_indent() {
        let old = "- one\n- two";
        let new = format!("- one\n- two\n- three {}", "and more ".repeat(10));
        let r = compare(old, &new, &whole());
        let c = changed(&r);
        assert_eq!(c.len(), 1);
        assert!(c[0].old.is_none());
        let rows = wrap(c[0].new.as_ref().unwrap(), 30);
        assert!(plain(&rows[0]).starts_with("• three"), "{rows:?}");
        assert!(
            rows[1..].iter().all(|l| plain(l).starts_with("  ")),
            "{rows:?}"
        );
    }

    /// <tyr-item id="d5630d14-b4ab-48cc-9527-4b4ec420e993" type="unittest">
    /// A change only to the Markdown (`*b*` to `_b_`) is no change in the rendered diff.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn markup_only_changes_show_nothing() {
        assert!(compare("a *b* c", "a _b_ c", &whole()).is_empty());
        assert!(compare("**x**", "__x__", &whole()).is_empty());
    }

    /// <tyr-item id="fc7b4c7b-16c0-467a-9b00-53474d600dda" type="unittest">
    /// A list point without blanks, as in Chinese, starts beside its bullet and is cut at the
    /// row's end.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn text_without_blanks_starts_beside_its_bullet() {
        let l = render_unwrapped(&format!("- {}", "水泵".repeat(20)));
        let rows = wrap(&l[0], 30);
        assert!(plain(&rows[0]).starts_with("• 水泵水泵"), "{rows:?}");
        assert!(plain(&rows[1]).starts_with("  水"), "{rows:?}");
        assert!(rows.iter().all(|l| l.width() <= 30));
    }

    /// <tyr-item id="eecf17d1-f662-44df-a14b-c9263f8db687" type="unittest">
    /// Rendered table rows that fit are not wrapped again: their blanks, which align the
    /// columns, are kept.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn tables_keep_their_blanks() {
        let t = "| Signal | Max |\n|---|--:|\n| pedal | 20 |";
        let lines = render_unwrapped(t);
        for l in &lines {
            assert_eq!(wrap(l, 80), vec![l.clone()]);
        }
    }

    /// <tyr-item id="5f1e77a9-0b53-4197-870b-1f3577e0f100" type="unittest">
    /// A long table cell that changed is one changed row: the other rows of the table are
    /// not padded to its length, so they stay as they are, without empty rows below them
    /// once wrapped.
    /// <tyr-link type="verifies" target="3572b5d0-e9e7-4f7f-b226-98bb95250f08"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_cell_changes_its_row_only() {
        let long = "goes on ".repeat(20);
        let t = |end: &str| {
            format!("| Signal | Meaning |\n|---|---|\n| on | {long}{end} |\n| off | short |")
        };
        let r = compare(&t("first"), &t("the very last"), &whole());
        let c = changed(&r);
        assert_eq!(c.len(), 1, "{c:?}");
        assert_eq!(reversed(c[0].new.as_ref().unwrap()), ["the very last"]);
        for row in r.iter().flatten().filter(|r| !r.changed) {
            assert_eq!(wrap(row.new.as_ref().unwrap(), 40).len(), 1, "{row:?}");
        }
    }
}
