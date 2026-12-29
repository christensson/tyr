//! What of the top line's parts is shown in the room beside its tabs: whole parts, never a
//! number or a word cut in its middle.

use super::{cut, faint};
use ratatui::style::Style;
use ratatui::text::Span;

/// A part of the top line: a count with its word, a name, a mark.
#[derive(Clone)]
pub(super) struct Part {
    text: Span<'static>,
    /// What says the same in less room.
    short: Option<String>,
    /// The columns down to which the text may be cut with `…`: a name's, never a count's.
    least: Option<usize>,
    /// Which part goes first where room is short: the lowest.
    keep: u8,
}

/// The project's name stays, in as little as these columns.
const NAME: usize = 8;
/// The columns between two parts.
const GAP: usize = 2;

impl Part {
    pub(super) fn new(text: impl Into<String>, style: Style, keep: u8) -> Part {
        Part {
            text: Span::styled(text.into(), style),
            short: None,
            least: None,
            keep,
        }
    }

    pub(super) fn or(mut self, short: String) -> Part {
        self.short = Some(short);
        self
    }

    /// A name, which may be cut.
    pub(super) fn name(self) -> Part {
        Part {
            least: Some(NAME),
            ..self
        }
    }

    fn width(&self) -> usize {
        self.text.width()
    }

    /// The columns it takes at the least.
    fn needs(&self) -> usize {
        self.least.unwrap_or(usize::MAX).min(self.width())
    }
}

/// The columns `parts` take in full.
pub(super) fn width(parts: &[Part]) -> usize {
    sum(parts, Part::width)
}

fn sum(parts: &[Part], of: impl Fn(&Part) -> usize) -> usize {
    (parts.iter().map(|p| of(p) + GAP).sum::<usize>()).saturating_sub(GAP)
}

/// `parts`, the project's name first, in `room` columns, and whether all of them are there.
/// Where they don't fit, first those that can say it shorter do, then the names are cut, then
/// parts go whole, by [`Part::keep`], and one `…` at the end stands for them.
pub(super) fn fitted(mut parts: Vec<Part>, room: usize) -> (Vec<Span<'static>>, bool) {
    let mut order: Vec<usize> = (0..parts.len()).collect();
    order.sort_by_key(|i| parts[*i].keep);
    for i in order {
        if width(&parts) > room
            && let Some(short) = parts[i].short.take()
        {
            parts[i].text.content = short.into();
        }
    }
    let mut all = true;
    let needed = |parts: &[Part], all| sum(parts, Part::needs) + if all { 0 } else { GAP + 1 };
    while needed(&parts, all) > room && parts.len() > 1 {
        let next = (1..parts.len()).min_by_key(|i| parts[*i].keep);
        parts.remove(next.unwrap_or(1));
        all = false;
    }
    // What the cut names need not give up they keep, the project's first.
    let mut spare = room.saturating_sub(needed(&parts, all));
    let mut spans = Vec::new();
    for p in parts {
        let mut to = p.needs();
        let more = spare.min(p.width() - to);
        to += more;
        spare -= more;
        if spans.is_empty() && !all {
            to = to.min(room.saturating_sub(GAP + 1));
        }
        // A name of a letter or two names nothing.
        if to < p.width() && to < 3 {
            all = false;
            continue;
        }
        let text = match to < p.width() {
            true => cut(&p.text.content, to),
            false => p.text.content.into_owned(),
        };
        spans.push(Span::styled(text + "  ", p.text.style));
    }
    if !all && room > 0 {
        spans.push(Span::styled("…", faint()));
    }
    (spans, all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(parts: &[Part], room: usize) -> (String, bool) {
        let (spans, all) = fitted(parts.to_vec(), room);
        (spans.iter().map(|s| s.content.as_ref()).collect(), all)
    }

    /// <tyr-item id="fbdd6dde-d7a9-47d7-9139-59a33f477c71" type="unittest">
    /// In any room, the top line shows each count whole and with its word, or not at all, and
    /// then ends in `…`: the known gaps shorter first, then the project's name cut down to 8
    /// columns, then the warnings go, the gaps, the known gaps and at last the errors. Where all
    /// fits nothing is changed.
    /// <tyr-link type="verifies" target="4f43a673-49b9-42bd-ae9c-c48a445f5465"></tyr-link>
    /// </tyr-item>
    #[test]
    fn top_line_never_cuts_a_count() {
        let s = Style::new();
        let parts = [
            Part::new("lamps/street-lights", s, u8::MAX).name(),
            Part::new("212 errors", s, 9),
            Part::new("170 gaps", s, 3),
            Part::new("76 warnings", s, 2),
            Part::new("104 known gaps", s, 4).or("104 known".into()),
        ];
        let full = "lamps/street-lights  212 errors  170 gaps  76 warnings  104 known gaps  ";
        let mut before = 0;
        for room in 0..=200 {
            let (l, all) = line(&parts, room);
            assert!(l.trim_end().chars().count() <= room, "{room}: {l}");
            assert_eq!(all, !l.ends_with('…') && room > 0, "{room}: {l}");
            let mut said: Vec<&str> = l.split("  ").filter(|p| !p.is_empty()).collect();
            if !all {
                assert_eq!(said.pop(), (room > 0).then_some("…"), "{room}: {l}");
            }
            if let Some(name) = said.first().copied() {
                let whole = name == "lamps/street-lights";
                assert!(whole || name.ends_with('…'), "{room}: {l}");
                assert!(whole || name.chars().count() >= 8 || said.len() == 1, "{l}");
                said.remove(0);
            }
            // What goes, goes in this order.
            let known = match said.last() {
                Some(&"104 known gaps") => "104 known gaps",
                _ => "104 known",
            };
            let expected: &[&str] = match said.len() {
                0 => &[],
                1 => &["212 errors"],
                2 => &["212 errors", known],
                3 => &["212 errors", "170 gaps", known],
                _ => &["212 errors", "170 gaps", "76 warnings", known],
            };
            assert_eq!(said, expected, "{room}: {l}");
            assert_eq!(all, said.len() == 4, "{room}: {l}");
            assert!(said.len() >= before, "{room}: {l}");
            before = said.len();
            assert_eq!(l == full, room >= full.len() - 2, "{room}: {l}");
        }
        assert_eq!(before, 4);
        let at = |room| line(&parts, room).0;
        // A sign that is wider than its characters each: measured as drawn.
        let sign = [
            Part::new("⚠️⚠️⚠️⚠️⚠️ lamps", s, u8::MAX).name(),
            Part::new("9 errors", s, 9),
        ];
        for room in 0..30 {
            let (spans, _) = fitted(sign.to_vec(), room);
            let used: usize = spans.iter().map(Span::width).sum();
            assert!(used <= room + GAP, "{room}: {spans:?}");
        }
        assert_eq!(at(23), "lamps/s…  212 errors  …");
        assert_eq!(at(21), "lamps/street-ligh…  …");
    }
}
