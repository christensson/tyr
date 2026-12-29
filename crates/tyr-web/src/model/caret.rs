//! The text box of the Source when its text is changed under the user: what they look at and
//! where they type stays where it is.

use wasm_bindgen::JsCast;
use web_sys::HtmlTextAreaElement;

/// The text box of the model's editor, while it is open.
fn text_box() -> Option<HtmlTextAreaElement> {
    crate::keyboard::drawn_one(".model-editor textarea")?
        .dyn_into()
        .ok()
}

/// How high a line of it is, in pixels.
fn line_height(t: &HtmlTextAreaElement) -> f64 {
    web_sys::window()
        .and_then(|w| w.get_computed_style(t).ok().flatten())
        .and_then(|c| c.get_property_value("line-height").ok())
        .and_then(|h| h.trim_end_matches("px").parse().ok())
        .unwrap_or(20.0)
}

/// Where each line of a text begins in the other, both as a text box has them.
struct Moved<'a> {
    old: Vec<&'a str>,
    new: Vec<&'a str>,
    same: Vec<(usize, usize)>,
}

impl<'a> Moved<'a> {
    fn new(old: &'a str, new: &'a str) -> Moved<'a> {
        let (old, new): (Vec<&str>, Vec<&str>) =
            (old.split('\n').collect(), new.split('\n').collect());
        let same = tyr_core::diff::same_lines(&old, &new);
        Moved { old, new, same }
    }

    /// The new place of line `k` (from 0): of one that went, as far below the last line kept
    /// before it as it was.
    fn line(&self, k: usize) -> usize {
        let before = self.same.partition_point(|(o, _)| *o <= k);
        let k = match before.checked_sub(1).map(|i| self.same[i]) {
            Some((o, n)) => n + (k - o),
            None => k,
        };
        k.min(self.new.len() - 1)
    }

    /// The new place of the caret at `at`, in the units a text box counts in (UTF-16): the
    /// same line and column.
    fn caret(&self, at: u32) -> u32 {
        let wide = |l: &str| l.encode_utf16().count() as u32;
        let (mut line, mut column) = (0, at);
        while line + 1 < self.old.len() && column > wide(self.old[line]) {
            column -= wide(self.old[line]) + 1;
            line += 1;
        }
        let line = self.line(line);
        let before: u32 = self.new[..line].iter().map(|l| wide(l) + 1).sum();
        before + column.min(wide(self.new[line]))
    }
}

/// Put `new` in place of `old`, both as the file has them, into the editor's text box: the
/// caret, the selection and the lines in sight stay at the same text.
pub fn put_text(old: &str, new: &str) {
    let Some(t) = text_box() else {
        return;
    };
    let (old, new) = (
        tyr_core::diff::in_text_box(old),
        tyr_core::diff::in_text_box(new),
    );
    let m = Moved::new(&old, &new);
    let at = |v: Result<Option<u32>, _>| v.ok().flatten().unwrap_or(0);
    let (start, end) = (at(t.selection_start()), at(t.selection_end()));
    let high = line_height(&t);
    let top = f64::from(t.scroll_top());
    let first = (top / high) as usize;
    t.set_value(&new);
    let _ = t.set_selection_range(m.caret(start), m.caret(end));
    let by = m.line(first) as f64 - first as f64;
    t.set_scroll_top((top + by * high) as i32);
}

/// Where line `line` (from 1) of `old` is in `new`; `None` when it went, or stands among lines
/// that repeat, so that it is not sure which of them it is.
pub fn line_now(old: &str, new: &str, line: usize) -> Option<usize> {
    let (old, new) = (
        tyr_core::diff::in_text_box(old),
        tyr_core::diff::in_text_box(new),
    );
    let (mut o, mut n): (Vec<&str>, Vec<&str>) =
        (old.split('\n').collect(), new.split('\n').collect());
    let k = line.checked_sub(1).filter(|k| *k < o.len())?;
    let find = |o: &[&str], n: &[&str], k: usize| {
        let same = tyr_core::diff::same_lines(o, n);
        same.into_iter().find(|(a, _)| *a == k).map(|(_, b)| b)
    };
    let from_the_top = find(&o, &n, k)?;
    o.reverse();
    n.reverse();
    let from_the_end = n.len() - 1 - find(&o, &n, o.len() - 1 - k)?;
    (from_the_top == from_the_end).then_some(from_the_top + 1)
}

/// Where the text of line `line` (from 1) begins in `text`, after its indent, in the units a
/// text box counts in.
fn start_of(text: &str, line: usize) -> u32 {
    let mut at = 0;
    for (k, l) in text.split('\n').enumerate() {
        if k + 1 == line {
            return at + (l.len() - l.trim_start_matches([' ', '\t']).len()) as u32;
        }
        at += l.encode_utf16().count() as u32 + 1;
    }
    at.saturating_sub(1)
}

/// Put the caret on line `line` (from 1), a third down the text box, once that is drawn. The
/// caret alone: chosen text would be gone with the next letter.
pub fn go_to(line: usize) {
    crate::keyboard::drawn(move || {
        let Some(t) = text_box() else {
            return false;
        };
        let at = start_of(&t.value(), line);
        let _ = t.set_selection_range(at, at);
        let above = f64::from(t.client_height()) / 3.0;
        t.set_scroll_top((line as f64 * line_height(&t) - above) as i32);
        true
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="7cc12b04-07dc-41a9-a4a2-75498d20bf47" type="unittest">
    /// When a change of theirs is merged into the model's text, the caret stays at the same
    /// letter: with lines added or taken away above it, below it, in place of its own line, at
    /// the start and at the end of the text, counted as a text box counts.
    /// <tyr-link type="verifies" target="e7e9e35f-4f97-4b39-9ea1-54efe54e0585"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_caret_stays_at_its_letter() {
        let old = "a: 1\n# é 😀 x\nb: 2\n";
        // The caret where `|` stands, in UTF-16.
        let at = |t: &str| t[..t.find('|').unwrap()].encode_utf16().count() as u32;
        let moves = |from: &str, to: &str| {
            let (old, new) = (from.replace('|', ""), to.replace('|', ""));
            assert_eq!(
                Moved::new(&old, &new).caret(at(from)),
                at(to),
                "{from} → {to}"
            );
        };
        moves("a: 1\n# é 😀 x|\nb: 2\n", "new\na: 1\n# é 😀 x|\nb: 2\n");
        moves("a: 1\n# é 😀 x|\nb: 2\n", "a: 1\n# é 😀 x|\nnew\nb: 2\n");
        moves("a: 1\n# é 😀 x\nb: |2\n", "# é 😀 x\nb: |2\n");
        moves("|a: 1\n# é 😀 x\nb: 2\n", "n\nn\n|a: 1\n# é 😀 x\nb: 2\n");
        moves("a: 1\n# é 😀 x\nb: 2\n|", "a: 1\n# é 😀 x\nb: 2\nc: 3\n|");
        moves("a: 1\nb: 22|\nc: 3", "a: 1\nb: 9|\nc: 3");
        moves("a: 1\nb: 2\nc: |3", "x|");
        for k in 0..=old.encode_utf16().count() as u32 {
            assert_eq!(Moved::new(old, old).caret(k), k);
        }
    }

    /// <tyr-item id="d0dc7038-960d-49a2-8a74-793b741f37dd" type="unittest">
    /// Led to a line of the model's text, the caret stands where the text of that very line
    /// begins, after its indent, counted as a text box counts; of a line past the end at the end.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_caret_goes_to_a_line() {
        let t = "# é 😀\nitems:\n  - name: a\n\n\tb";
        let wide = |s: &str| s.encode_utf16().count() as u32;
        for (line, before) in [
            (1, ""),
            (2, "# é 😀\n"),
            (3, "# é 😀\nitems:\n  "),
            (4, "# é 😀\nitems:\n  - name: a\n"),
            (5, "# é 😀\nitems:\n  - name: a\n\n\t"),
            (9, t),
        ] {
            assert_eq!(start_of(t, line), wide(before), "{line}");
        }
    }

    /// <tyr-item id="606bfe6a-15d1-4449-8030-86493cad310e" type="unittest">
    /// The Summary's way to an entry of the file finds it in the text being edited too, where
    /// lines were added or taken away above it; one that went, or that stands beside a new one
    /// it can't be told from, has no line there, never the other's.
    /// <tyr-link type="verifies" target="3fe418d2-e53a-45b8-bd80-f78464408c56"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_entry_of_the_file_in_the_text_edited() {
        let file = "links:\n  - name: verifies\n    from: test\n    to: req\n";
        assert_eq!(line_now(file, file, 2), Some(2));
        assert_eq!(line_now(file, &format!("# x\n{file}"), 2), Some(3));
        assert_eq!(line_now(&file.replace('\n', "\r\n"), file, 4), Some(4));
        assert_eq!(line_now(file, &file.replace("verifies", "shows"), 2), None);
        let added = file.replace("links:\n", "links:\n  - name: verifies\n    from: a\n");
        assert_ne!(line_now(file, &added, 2), Some(2));
        assert_eq!(line_now(file, file, 9), None);
    }
}
