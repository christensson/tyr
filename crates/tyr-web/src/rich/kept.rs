//! Whether rich text keeps a text (ADR 0021): asked before the editor opens it, and of
//! each change it makes. What it does not keep is edited as Markdown.

use super::{
    Block, Edited, Inline, Kind, ReadBack, blocks, content, editable, list_items, quoted, same_as,
    write_block,
};

/// The word added to each paragraph and item to see what an edit would do.
const ADDED: &str = " zq9q";

/// Stands for a formula or a `\$` where words are compared: written as it is, it is never
/// lost. A private character, in no text.
pub const HELD: char = '\u{e0cb}';

/// A block as the editor shows it, before any change.
fn shown(b: &Block) -> Option<Edited> {
    let c = content(b)?;
    Some(match b.kind {
        Kind::Paragraph => Edited::Paragraph(c.into_iter().next()?),
        Kind::Heading(n) => Edited::Heading(n, c.into_iter().next()?),
        Kind::Quote => Edited::Quote(c.into_iter().map(Edited::Paragraph).collect()),
        Kind::List { ordered } => Edited::List {
            ordered,
            items: list_items(&b.src)?,
        },
        Kind::Atom => return None,
    })
}

/// `e` with a word added at the end of each of its paragraphs or items.
fn with_a_word(e: &mut Edited) {
    let add = |runs: &mut Vec<Inline>| runs.push(super::text(ADDED));
    match e {
        Edited::Paragraph(r) | Edited::Heading(_, r) => add(r),
        Edited::Quote(parts) => parts.iter_mut().for_each(with_a_word),
        Edited::List { items, .. } => items.iter_mut().for_each(|i| add(&mut i.runs)),
        Edited::Source(_) => {}
    }
}

/// The formulas and `\$` of each paragraph and item of a text, their white space as one space.
fn formulas(src: &str) -> Vec<Vec<String>> {
    let one = |r: &Inline| match r.parts().0 {
        Inline::AsWritten(s) => Some(s.split_whitespace().collect::<Vec<_>>().join(" ")),
        _ => None,
    };
    let texts = blocks(src).0;
    let texts = texts.iter().filter_map(content).flatten();
    texts.map(|r| r.iter().filter_map(one).collect()).collect()
}

/// The first formula or `\$` of `e` that is not as it was in `src`, which `e` is written as.
fn changed(e: &Edited, src: &str) -> Option<String> {
    fn all<'a>(e: &'a Edited, out: &mut Vec<&'a str>) {
        let mut add = |runs: &'a [Inline]| {
            out.extend(runs.iter().filter_map(|r| match r.parts().0 {
                Inline::AsWritten(s) => Some(s.as_str()),
                _ => None,
            }));
        };
        match e {
            Edited::Paragraph(r) | Edited::Heading(_, r) => add(r),
            Edited::List { items, .. } => items.iter().for_each(|i| add(&i.runs)),
            Edited::Quote(parts) => parts.iter().for_each(|p| all(p, out)),
            Edited::Source(_) => {}
        }
    }
    let mut own = Vec::new();
    all(e, &mut own);
    if own.is_empty() {
        return None;
    }
    let src = match e {
        Edited::Quote(_) => quoted(src).unwrap_or_default(),
        _ => src.to_string(),
    };
    // What a line of it is indented by is the block's.
    let lines = |s: &str| s.split('\n').map(str::trim).collect::<Vec<_>>().join("\n");
    let src = lines(&src);
    let mut at = 0;
    for f in own {
        // On one line where its lines would start a block, as in a heading.
        let forms = [lines(f), f.replace('\n', " ")];
        let found = forms
            .iter()
            .filter_map(|f| Some((src[at..].find(f.as_str())?, f.len())));
        match found.min() {
            Some((k, n)) => at += k + n,
            None => return Some(f.to_string()),
        }
    }
    None
}

/// The line (from 1) of the first block that rich text would damage: a word added to it,
/// the text around it would no longer read as it did, or a formula would not be the same.
/// Each block is written with that word
/// and drawn between its neighbours, as the views draw them; without the word this must be
/// what the text drew.
pub fn unsafe_at(text: &str) -> Option<usize> {
    let (bs, _) = blocks(text);
    let drawn = |md: &str| {
        let html = crate::md::render(md, &(), false).replace(ADDED, "");
        let mut html = html.split_whitespace().collect::<Vec<_>>().join(" ");
        // An item over several lines is drawn as a paragraph, one on a single line not.
        // Two bold texts with a space between are written as one.
        for (p, none) in [
            ("</strong> <strong>", " "),
            ("</em> <em>", " "),
            ("<li><p>", "<li>"),
            ("</p></li>", "</li>"),
            ("</p><ul", "<ul"),
            ("</p><ol", "<ol"),
        ] {
            html = html.replace(p, none);
        }
        html
    };
    let mut line = 1;
    for (k, b) in bs.iter().enumerate() {
        line += b.gap.matches('\n').count();
        if editable(b)
            && let Some(mut e) = shown(b)
        {
            with_a_word(&mut e);
            let written = write_block(&e, Some(&b.src));
            if formulas(&b.src) != formulas(&written) {
                return Some(line);
            }
            let (before, after) = (k.checked_sub(1).map(|p| &bs[p]), bs.get(k + 1));
            let around = |src: &str| {
                format!(
                    "{}{}{src}{}{}",
                    before.map_or("", |b| &b.src),
                    b.gap,
                    after.map_or("", |a| &a.gap),
                    after.map_or("", |a| &a.src),
                )
            };
            if drawn(&around(&b.src)) != drawn(&around(&written)) {
                return Some(line);
            }
        }
        line += b.src.matches('\n').count();
    }
    None
}

/// The line (from 1) where `b` stops being `a`; `None` when they are the same.
pub fn differs_at(a: &str, b: &str) -> Option<usize> {
    let same = a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count();
    (a != b).then(|| 1 + a.as_bytes()[..same].iter().filter(|c| **c == b'\n').count())
}

/// The words of runs, without those of references, which are their targets'. A formula is
/// one [`HELD`], or, where it is `read` again, its source: it was typed as text.
fn words(runs: &[Inline], read: bool, out: &mut String) {
    for r in runs {
        match r.parts().0 {
            Inline::Text { text, .. } | Inline::Link { text, .. } | Inline::Code(text) => {
                out.push_str(text);
            }
            Inline::AsWritten(src) if read => out.push_str(src),
            Inline::AsWritten(_) => out.push(HELD),
            Inline::Break => out.push(' '),
            Inline::Ref(_) | Inline::NewRef(_) | Inline::Marked { .. } => {}
        }
    }
    out.push(' ');
}

/// The words read from the page.
fn words_read(e: &Edited, out: &mut String) {
    match e {
        Edited::Paragraph(r) | Edited::Heading(_, r) => words(r, false, out),
        Edited::Quote(parts) => parts.iter().for_each(|p| words_read(p, out)),
        Edited::List { items, .. } => items.iter().for_each(|i| words(&i.runs, false, out)),
        Edited::Source(_) => {}
    }
}

/// The words of a text as the views draw it.
fn drawn_words(src: &str) -> String {
    let html = crate::md::render(src, &(), false);
    let mut out = String::new();
    for (k, part) in html.split('<').enumerate() {
        let text = match part.split_once('>') {
            Some((tag, text)) if k > 0 => {
                let name = tag.trim_start_matches('/').split(' ').next().unwrap_or("");
                if !matches!(name, "strong" | "em" | "code" | "a" | "span" | "del") {
                    out.push(' ');
                }
                text
            }
            _ => part,
        };
        out.push_str(text);
    }
    for (e, c) in [
        ("&lt;", "<"),
        ("&gt;", ">"),
        ("&quot;", "\""),
        ("&#39;", "'"),
        ("&amp;", "&"),
    ] {
        out = out.replace(e, c);
    }
    out.push(' ');
    out
}

/// `runs` with [`HELD`] for each formula and `\$`.
fn held(runs: &[Inline]) -> Vec<Inline> {
    let one = |r: &Inline| match r.parts() {
        (Inline::AsWritten(_), bold, italic) => Inline::Text {
            text: HELD.to_string(),
            bold,
            italic,
        },
        _ => r.clone(),
    };
    super::merge(runs.iter().map(one).collect())
}

/// The words of `e` once written and read again.
fn words_written(e: &Edited, like: Option<&str>, out: &mut String) {
    if let Edited::Source(_) = e {
        return;
    }
    let e = &match e {
        Edited::Paragraph(r) => Edited::Paragraph(held(r)),
        Edited::Heading(n, r) => Edited::Heading(*n, held(r)),
        Edited::List { ordered, items } => Edited::List {
            ordered: *ordered,
            items: (items.iter())
                .map(|i| super::Item {
                    runs: held(&i.runs),
                    ..i.clone()
                })
                .collect(),
        },
        Edited::Quote(parts) => Edited::Quote(
            (parts.iter())
                .map(|p| match p {
                    Edited::Paragraph(r) => Edited::Paragraph(held(r)),
                    p => p.clone(),
                })
                .collect(),
        ),
        e => e.clone(),
    };
    let src = write_block(e, like);
    let src = match e {
        Edited::Quote(parts) if parts.iter().any(|p| matches!(p, Edited::Source(_))) => {
            // Its source blocks have no words of the editor's: the others one by one.
            return parts.iter().for_each(|p| words_written(p, None, out));
        }
        Edited::Quote(_) => quoted(&src).unwrap_or_default(),
        _ => src,
    };
    for b in blocks(&src).0 {
        match content(&b) {
            Some(c) => c.iter().for_each(|runs| words(runs, true, out)),
            // Not read by the editor, yet it may be drawn as it stands.
            None => out.push_str(&drawn_words(&b.src)),
        }
    }
}

/// The first word that is `shown` in the editor (blocks edited as source left out) but not
/// read from it, or not in what is written of it; the last word when one too many is
/// written. `None`: nothing is lost.
pub fn lost(read: &[ReadBack], shown: &str) -> Option<String> {
    let (mut got, mut kept) = (String::new(), String::new());
    for r in read {
        words_read(&r.edited, &mut got);
        match r.src.as_deref().is_some_and(|s| same_as(s, &r.edited)) {
            true => words_read(&r.edited, &mut kept),
            false => {
                let src = r.src.as_deref();
                if let Some(f) = changed(&r.edited, &write_block(&r.edited, src)) {
                    return Some(f);
                }
                words_written(&r.edited, src, &mut kept);
            }
        }
    }
    let plain = |s: &str| s.replace(['\u{200b}', '\u{feff}'], "");
    let (shown, got, kept) = (plain(shown), plain(&got), plain(&kept));
    [&got, &kept].into_iter().find_map(|s| {
        let (mut a, mut b) = (shown.split_whitespace(), s.split_whitespace());
        let mut last = "";
        loop {
            match (a.next(), b.next()) {
                (None, None) => return None,
                (Some(x), Some(y)) if x == y => last = x,
                (Some(x), _) => return Some(x.to_string()),
                (None, _) => return Some(last.to_string()),
            }
        }
    })
}

/// Where the caret goes in `md` when the editor turns to Markdown: `marked` is the same
/// text written with [`CARET`] at the caret, and may wrap its lines otherwise. Counted as a
/// text area counts; the text's end when it is not known.
pub fn caret_in(md: &str, marked: &str) -> u32 {
    let solid = |s: &str| s.chars().filter(|c| !c.is_whitespace()).count();
    let mut left = marked
        .find(CARET)
        .map_or(usize::MAX, |i| solid(&marked[..i]));
    let mut at = 0;
    for c in md.chars() {
        if left == 0 {
            break;
        }
        left -= usize::from(!c.is_whitespace());
        at += c.len_utf16();
    }
    at as u32
}

/// Stands for the caret in [`caret_in`]: a private character, in no text.
pub const CARET: char = '\u{e0ca}';

#[cfg(test)]
mod tests {
    use super::super::{assemble, text};
    use super::*;

    /// <tyr-item id="67d8cf93-2ca6-4395-aa4c-d89dfa2a3c3a" type="unittest">
    /// Rich text is offered for a text only when a word added to any of its paragraphs or
    /// items leaves the rest reading as it did; else the line of the first block that would
    /// be damaged is named. All Markdown files of the repository and its examples are
    /// offered.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rich_text_is_offered_where_it_keeps_the_text() {
        for ok in [
            "",
            "One\ntwo.\n\n- a\n\n  - b\n- c\n\n> q\n>\n> r\n\n| a | b |\n| --- | --- |\n| 1 | 2 |",
            "1. a\n\n   more\n2. b\n\nAfter **that**\\\nline.",
        ] {
            assert_eq!(unsafe_at(ok), None, "{ok:?}");
        }
        // A line of `=` under an item, which would be text of it.
        assert_eq!(unsafe_at("One.\n\nTwo.\n\n- a\n  ===\n"), Some(5));
        // By itself it would keep: what is above it makes its words another thing.
        assert_eq!(unsafe_at("| a |\n|---|\n| b |\n- a\n\n  b"), Some(6));
        assert_eq!(unsafe_at("- a\n\n  b"), None);
        // Markers out of line stay so.
        assert_eq!(unsafe_at("  - a\n- b\n"), None);
        let mut texts = 0;
        let mut alarms = Vec::new();
        for (name, text) in crate::rich::tests::documents() {
            texts += 1;
            if let Some(l) = unsafe_at(&text) {
                alarms.push(format!("{name}:{l}"));
            }
        }
        assert!(texts > 20, "{texts}");
        assert!(
            alarms.is_empty(),
            "{} of {texts}: {alarms:#?}",
            alarms.len()
        );
        assert_eq!(differs_at("a\nb\nc", "a\nb\nd"), Some(3));
        assert_eq!(differs_at("a", "a"), None);
    }

    /// <tyr-item id="d309d89e-b013-475e-b536-07ea2a4f5898" type="unittest">
    /// A formula or `\$` that would be written otherwise than it was is found, also one that
    /// only got a line break or a backslash inside; dollars of two items or paragraphs are no
    /// formula together.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_changed_formula_is_found() {
        let f = r"$S = \{1, 2\}$";
        assert_ne!(formulas(f), formulas("$S = {1, 2}$"));
        assert_ne!(formulas(r"\$5"), formulas("$5"));
        assert_eq!(formulas("- $5\n- 10$ x"), [[""; 0], [""; 0]]);
        let e = Edited::Paragraph(vec![text("a"), Inline::AsWritten(f.into()), text("b")]);
        assert_eq!(changed(&e, &format!("a{f}b")), None);
        for bad in [
            "a$S = {1, 2}$b",
            "a$S = \\{1,\n2\\}$b",
            r"a$S \= \{1, 2\}$b",
        ] {
            assert_eq!(changed(&e, bad).as_deref(), Some(f), "{bad}");
        }
    }

    /// <tyr-item id="e0516a72-b90a-4170-857e-ea84738b5d12" type="unittest">
    /// A word the editor shows that is not read from it, or not in what it writes, is
    /// found: cells run together, a word dropped; what is written as shown, blocks edited
    /// as source left out, loses nothing.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_lost_word_is_found() {
        let read = |edited| ReadBack {
            gap: None,
            at: None,
            src: None,
            edited,
        };
        let p = |s: &str| read(Edited::Paragraph(vec![text(s)]));
        let r = [
            p("One # two"),
            read(Edited::Source("| x |".into())),
            read(Edited::Quote(vec![
                Edited::Paragraph(vec![text("q"), Inline::Break, text("- r")]),
                Edited::Source("```\nz\n```".into()),
            ])),
            read(Edited::Heading(
                2,
                vec![Inline::Code("a ` b".into()), text(" 1. c")],
            )),
        ];
        assert_eq!(lost(&r, "One # two\nq\u{200b} - r a ` b 1.\u{a0}c"), None);
        assert!(!assemble(&r, "", "").is_empty());
        assert_eq!(lost(&[p("ZoneSet")], "Zone Set").as_deref(), Some("Zone"));
        assert_eq!(lost(&[p("One")], "One two").as_deref(), Some("two"));
        assert_eq!(lost(&[p("One two")], "One").as_deref(), Some("One"));
        // Going over to Markdown, the caret goes along.
        let at = |md: &str, marked: &str| caret_in(md, marked) as usize;
        assert_eq!(
            at("## T\n\nOne\ntwo", &format!("## T\n\nOne tw{CARET}o")),
            12
        );
        assert_eq!(at("One", "One"), 3);
    }
}
