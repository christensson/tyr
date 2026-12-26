//! Marks typed as Markdown in the rich editor: `**x**` becomes bold and `` `x` `` code once
//! its closing mark is typed.

use wasm_bindgen::JsCast;
use web_sys::{Element, Node};

use super::document;

/// Stands for an element (code, a reference) in the text [`closed`] reads.
const HELD: char = '\u{fffc}';

/// The mark that the last character of `line` (its text up to the caret) closes: where its
/// opening mark starts, how long that is, and the element it makes. Not one inside a word
/// or beside a space, as in `2 * 3 * 4`, nor one around nothing.
fn closed(line: &[char]) -> Option<(usize, usize, &'static str)> {
    let (n, tag) = match line {
        [.., '*', '*'] => (2, "strong"),
        [.., '`'] => (1, "code"),
        _ => return None,
    };
    let c = line[line.len() - 1];
    let end = line.len() - n;
    // The mark before this one is its opening mark, or there is none.
    let last = line[..end].iter().rposition(|x| *x == c)?;
    let at = (last + 1).checked_sub(n)?;
    let held = &line[last + 1..end];
    let beside = |x: Option<&char>| x.is_none_or(|x| x.is_whitespace());
    let opens = line[at..=last].iter().all(|x| *x == c)
        && !(line[..at].last()).is_some_and(|x| x.is_alphanumeric() || *x == c);
    let code = tag == "code" && held.contains(&HELD);
    // A code being typed keeps its `**`.
    let in_code = tag == "strong"
        && (line.iter().rposition(|x| *x == '`')).is_some_and(|i| {
            !beside(line.get(i + 1))
                && !(line[..i].last()).is_some_and(|x| x.is_alphanumeric() || *x == '`')
        });
    (opens && !beside(held.first()) && !beside(held.last()) && !code && !in_code)
        .then_some((at, n, tag))
}

/// Makes the mark element where `typed`, put in just now, closes a mark: before it, the
/// text is as typed. `done` runs first, once it is known that there is one.
pub(super) fn close(typed: &str, done: impl FnOnce()) -> bool {
    matches!(typed, "*" | "`") && make(done).is_some()
}

fn make(done: impl FnOnce()) -> Option<()> {
    let sel = web_sys::window()?.get_selection().ok()??;
    let (node, at) = (sel.anchor_node()?, sel.anchor_offset() as usize);
    let find = || {
        if node.node_type() != Node::TEXT_NODE {
            return None;
        }
        // The line up to the caret, each character with its text and its place there.
        let mut line: Vec<(char, Node, usize)> = Vec::new();
        let mut n = Some(node.clone());
        while let Some(x) = n {
            n = x.previous_sibling();
            let mut part = Vec::new();
            if x.node_type() == Node::TEXT_NODE {
                let mut k = 0;
                for ch in x.text_content().unwrap_or_default().chars() {
                    // The editor's space without width is no text of the user's.
                    if ch != '\u{200b}' && (!x.is_same_node(Some(&node)) || k < at) {
                        part.push((ch, x.clone(), k));
                    }
                    k += ch.len_utf16();
                }
            } else if x.node_name() == "BR" {
                break;
            } else {
                part.push((HELD, x, 0));
            }
            part.append(&mut line);
            line = part;
        }
        let text: Vec<char> = line.iter().map(|x| x.0).collect();
        let (open, len, tag) = closed(&text)?;
        // Nothing is marked in code or a link, nor made bold twice.
        let no = match tag {
            "code" => "code, a",
            _ => "code, a, strong, b",
        };
        let inside = node.parent_element()?.closest(no).ok()?.is_some();
        // The characters of a mark side by side in one text, the closing one's at the caret.
        let (_, first, from) = &line[open];
        let (_, last, to) = &line[open + len - 1];
        let (_, shut, start) = &line[line.len() - len];
        let whole = first.is_same_node(Some(last))
            && *to == from + len - 1
            && shut.is_same_node(Some(&node))
            && start + len == at;
        (!inside && whole).then(|| (first.clone(), *from as u32, len as u32, tag))
    };
    let (first, from, len, tag) = find()?;
    done();
    let d = document()?;
    let r = d.create_range().ok()?;
    let cut = |n: &Node, at: u32| {
        let _ = r.set_start(n, at);
        let _ = r.set_end(n, at + len);
        let _ = r.delete_contents();
    };
    let mut end = at as u32 - len;
    cut(&node, end);
    cut(&first, from);
    if first.is_same_node(Some(&node)) {
        end -= len;
    }
    let e: Element = d.create_element(tag).ok()?;
    r.set_start(&first, from).ok()?;
    r.set_end(&node, end).ok()?;
    r.surround_contents(&e).ok()?;
    // What is typed next is not marked: the caret stands in a text of its own.
    let next = d.create_text_node("\u{200b}");
    e.after_with_node_1(&next).ok()?;
    sel.collapse_with_offset(Some(&next), 1).ok()
}

/// Takes the space without width before the caret, which [`make`] put there, so that
/// Backspace takes out what is before it.
pub(super) fn step_back() {
    let held = || {
        let sel = web_sys::window()?.get_selection().ok()??;
        let (n, at) = (sel.anchor_node()?, sel.anchor_offset());
        let text = n.dyn_ref::<web_sys::Text>()?;
        n.previous_sibling()?;
        let before = at.checked_sub(1).filter(|_| sel.is_collapsed())?;
        let one = text.substring_data(before, 1).ok()?;
        (one == "\u{200b}").then(|| text.delete_data(before, 1).ok())?
    };
    held();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="c3fe312d-a82e-4a61-95f2-3e3e4388852e" type="unittest">
    /// `**x**` and `` `x` `` become bold and code when their closing mark is typed, also around
    /// a reference: not beside a space or inside a word, as in `2 * 3 * 4`, nor with nothing
    /// between, nor on the first `*` of the closing two, nor bold in a code
    /// being typed.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marks_close_as_typed() {
        let at = |t: &str| closed(&t.chars().collect::<Vec<_>>());
        assert_eq!(at("The **set**"), Some((4, 2, "strong")));
        assert_eq!(at("**two words**"), Some((0, 2, "strong")));
        assert_eq!(at("(`x`"), Some((1, 1, "code")));
        assert_eq!(at("ä `a * b`"), Some((2, 1, "code")));
        // Around a reference or code, which is no text of a code.
        assert_eq!(at("**see \u{fffc}, a**"), Some((0, 2, "strong")));
        assert_eq!(at("**\u{fffc}**"), Some((0, 2, "strong")));
        assert_eq!(at("`see \u{fffc}`"), None);
        // A backtick that opens no code.
        assert_eq!(at("don`t **x**"), Some((6, 2, "strong")));
        assert_eq!(at("`**x**`"), Some((0, 1, "code")));
        for t in [
            "",
            "*",
            "**",
            "***",
            "****",
            "`",
            "``",
            "```",
            "2 * 3 *",
            "2 ** 3 **",
            "2**3**",
            "** x**",
            "**x **",
            "**x*",
            "*x*",
            "a*b**",
            "***x**",
            "don`t `",
            "` `",
            "``x`",
            "**a* b**",
            "x**",
            "`**x**",
            "a (`b **x**",
        ] {
            assert_eq!(at(t), None, "{t:?}");
        }
    }
}
