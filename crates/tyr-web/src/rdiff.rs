//! A diff's text as it reads ("Rich text"), as the TUI's rendered diff (`mddiff.rs`): both
//! versions rendered into blocks that hold no other block ([`md::Leaf`]: a heading, a
//! paragraph, a list item's text, a table row, a line of code), the blocks compared with
//! the line diff that compares the text as written, and the changed words marked inside
//! each block's HTML. A list's numbers are not compared; a block whose Markdown alone
//! changed (its HTML, not its text) is shown with `≈`.

use tyr_core::diff::{self, Line, Op, Options};

use crate::md::{self, Holder, Kind, Leaf};

/// How a row of the comparison changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    /// The same block in both versions.
    Equal,
    /// Removed, added, or changed in its words or its kind.
    Changed,
    /// The same text, written otherwise (emphasis, a link's address).
    Markup,
}

/// A row of the comparison: the old block, the new one, or both, each as the HTML of its
/// cell with the changed words marked.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub old: Option<String>,
    pub new: Option<String>,
    pub change: Change,
    /// Why a pair whose words are the same changed: "Changed from heading 2 to paragraph".
    pub note: Option<String>,
}

/// What two blocks are compared by: what they are, where they stand and their HTML; not
/// a list item's number.
fn key(l: &Leaf) -> String {
    let marker = match l.marker {
        Some(md::Bullet::Bullet) => "•",
        Some(md::Bullet::Number(_)) => "1.",
        None => "",
    };
    format!(
        "{:?}\u{1f}{:?}\u{1f}{marker}\u{1f}{}",
        l.kind, l.holders, l.html
    )
    .replace(['\n', '\r'], " ")
}

/// What a block is called in a note.
fn name(l: &Leaf) -> String {
    match &l.kind {
        Kind::Heading(n) => format!("heading {n}"),
        Kind::Code(_) => "code".into(),
        Kind::Row => "table row".into(),
        Kind::Rule => "rule".into(),
        Kind::Label(_) => "label".into(),
        Kind::Footnote => "footnote".into(),
        Kind::Para if l.marker.is_some() => "list item".into(),
        // The innermost holder that is not a list item names it.
        Kind::Para => match l.holders.iter().rev().find(|h| **h != Holder::Item) {
            Some(Holder::Quote) => "quote".into(),
            Some(Holder::Alert(k)) => k.clone(),
            Some(Holder::Frame) => "paragraph in a tyr block".into(),
            _ => "paragraph".into(),
        },
    }
}

/// The two versions' blocks compared, in hunks of rows with `context` unchanged blocks
/// around each change; empty when they read the same and are written the same.
pub fn compare(a: &[Leaf], b: &[Leaf], context: usize) -> Vec<Vec<Row>> {
    let ka: Vec<String> = a.iter().map(key).collect();
    let kb: Vec<String> = b.iter().map(key).collect();
    let opts = Options {
        context,
        ignore_whitespace: false,
    };
    diff::hunks(&ka.join("\n"), &kb.join("\n"), &opts)
        .iter()
        .map(|h| {
            let mut rows = Vec::new();
            let mut k = 0;
            while k < h.lines.len() {
                let l = &h.lines[k];
                if l.op == Op::Equal {
                    let (o, n) = (at(a, l.old_line), at(b, l.new_line));
                    rows.push(Row {
                        old: o.map(|o| cell(o, &[], "del")),
                        new: n.map(|n| cell(n, &[], "ins")),
                        change: Change::Equal,
                        note: None,
                    });
                    k += 1;
                    continue;
                }
                let (mut dels, mut ins) = (Vec::new(), Vec::new());
                while k < h.lines.len() && h.lines[k].op != Op::Equal {
                    let l = &h.lines[k];
                    match l.op {
                        Op::Delete => dels.extend(at(a, l.old_line)),
                        _ => ins.extend(at(b, l.new_line)),
                    }
                    k += 1;
                }
                rows.extend(changed(&dels, &ins));
            }
            rows
        })
        .collect()
}

/// The block at a 1-based line of the diff.
fn at(leaves: &[Leaf], line: Option<usize>) -> Option<&Leaf> {
    leaves.get(line?.checked_sub(1)?)
}

/// What a block reads, as a line of its own; never empty, so that the line counts.
fn read(l: &Leaf) -> String {
    format!("\u{2}{}", plain(&l.html))
}

/// A run of removed blocks and the run of added blocks that replaced it, compared by
/// what they read: a pair that reads the same is a change of its Markdown or of its kind;
/// otherwise the changed words are marked, as `tyr diff` marks them in a line.
fn changed(dels: &[&Leaf], ins: &[&Leaf]) -> Vec<Row> {
    let ra: Vec<String> = dels.iter().map(|l| read(l)).collect();
    let rb: Vec<String> = ins.iter().map(|l| read(l)).collect();
    let whole = Options {
        context: usize::MAX,
        ignore_whitespace: false,
    };
    let lines: Vec<Line> = diff::hunks(&ra.join("\n"), &rb.join("\n"), &whole)
        .into_iter()
        .flat_map(|h| h.lines)
        .collect();
    let mut rows = Vec::new();
    if lines.is_empty() {
        // They read the same, block by block.
        for (o, n) in dels.iter().zip(ins) {
            rows.push(same_words(o, n));
        }
        return rows;
    }
    let mut k = 0;
    while k < lines.len() {
        let l = &lines[k];
        if l.op == Op::Equal {
            if let (Some(o), Some(n)) = (at_ref(dels, l.old_line), at_ref(ins, l.new_line)) {
                rows.push(same_words(o, n));
            }
            k += 1;
            continue;
        }
        let (mut old, mut new) = (Vec::new(), Vec::new());
        while k < lines.len() && lines[k].op != Op::Equal {
            let l = &lines[k];
            match l.op {
                Op::Delete => old.extend(at_ref(dels, l.old_line).map(|x| (x, flags(l)))),
                _ => new.extend(at_ref(ins, l.new_line).map(|x| (x, flags(l)))),
            }
            k += 1;
        }
        for r in 0..old.len().max(new.len()) {
            rows.push(Row {
                old: old.get(r).map(|(x, f)| cell(x, f, "del")),
                new: new.get(r).map(|(x, f)| cell(x, f, "ins")),
                change: Change::Changed,
                note: None,
            });
        }
    }
    rows
}

fn at_ref<'a>(leaves: &[&'a Leaf], line: Option<usize>) -> Option<&'a Leaf> {
    leaves.get(line?.checked_sub(1)?).copied()
}

/// A pair that reads the same: only its Markdown changed, or what it is (a heading's
/// level, a paragraph made a list item).
fn same_words(o: &Leaf, n: &Leaf) -> Row {
    let kind = |l: &Leaf| (l.kind.clone(), l.holders.clone(), l.marker.is_some());
    let (change, note) = if kind(o) == kind(n) {
        (Change::Markup, None)
    } else {
        let (a, b) = (name(o), name(n));
        let note = if a == b {
            "Changed in its list's depth or its quote".to_string()
        } else {
            format!("Changed from {a} to {b}")
        };
        (Change::Changed, Some(note))
    };
    Row {
        old: Some(cell(o, &[], "del")),
        new: Some(cell(n, &[], "ins")),
        change,
        note,
    }
}

/// Which characters of a line read by [`read`] changed, without its first (the mark that
/// keeps it from being empty); none when the diff has no words for it.
fn flags(l: &Line) -> Vec<bool> {
    l.segments
        .iter()
        .flat_map(|s| s.text.chars().map(move |_| s.changed))
        .skip(1)
        .collect()
}

/// Whether the rows show a change in what the text reads, not only in its Markdown.
pub fn reads_otherwise(hunks: &[Vec<Row>]) -> bool {
    hunks.iter().flatten().any(|r| r.change == Change::Changed)
}

/// A piece of HTML as [`plain`] and [`mark`] walk it.
enum Piece<'a> {
    /// A tag that adds nothing to the text.
    Tag(&'a str),
    /// A tag read as a blank: a table cell's end, a line break.
    Gap(&'a str),
    /// One character of the text: as written (an entity whole), and as read.
    Char(&'a str, char),
}

/// The HTML `md` writes, piece by piece: its tags end at the first `>` (an attribute's is
/// escaped), its only entities are those `md::escape` writes.
fn pieces(html: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = html;
    std::iter::from_fn(move || {
        let c = rest.chars().next()?;
        let len = match c {
            '<' => rest.find('>').map_or(1, |e| e + 1),
            '&' => (rest.char_indices().take(8))
                .find(|&(_, c)| c == ';')
                .map_or(1, |(e, _)| e + 1),
            c => c.len_utf8(),
        };
        let (p, r) = rest.split_at(len);
        rest = r;
        Some(match c {
            '<' if len > 1 => {
                let gap = matches!(p, "</td>" | "</th>") || p.starts_with("<br");
                if gap { Piece::Gap(p) } else { Piece::Tag(p) }
            }
            '&' if len > 1 => Piece::Char(
                p,
                match p {
                    "&amp;" => '&',
                    "&lt;" => '<',
                    "&gt;" => '>',
                    "&quot;" => '"',
                    "&#39;" => '\'',
                    _ => '?',
                },
            ),
            '\n' | '\r' => Piece::Char(p, ' '),
            c => Piece::Char(p, c),
        })
    })
}

/// The text a block's HTML shows, as one line: its tags left out, its entities read, a
/// table cell's end and a line break a blank (the words beside them stay apart).
pub fn plain(html: &str) -> String {
    pieces(html)
        .filter_map(|p| match p {
            Piece::Tag(_) => None,
            Piece::Gap(_) => Some(' '),
            Piece::Char(_, c) => Some(c),
        })
        .collect()
}

/// `html` with the characters `flags` marks (as [`plain`] counts them) in `<tag class="w">`,
/// closed and opened again around every tag, so that the HTML stays well formed.
pub fn mark(html: &str, flags: &[bool], tag: &str) -> String {
    if !flags.contains(&true) {
        return html.to_string();
    }
    let mut out = String::with_capacity(html.len() + 32);
    let (mut k, mut open) = (0, false);
    let close = |out: &mut String, open: &mut bool| {
        if std::mem::take(open) {
            out.push_str(&format!("</{tag}>"));
        }
    };
    for p in pieces(html) {
        match p {
            Piece::Tag(t) => {
                close(&mut out, &mut open);
                out.push_str(t);
            }
            Piece::Gap(t) => {
                close(&mut out, &mut open);
                out.push_str(t);
                k += 1;
            }
            Piece::Char(t, _) => {
                let on = flags.get(k).copied().unwrap_or(false);
                if on && !open {
                    out.push_str(&format!("<{tag} class=\"w\">"));
                    open = true;
                } else if !on {
                    close(&mut out, &mut open);
                }
                out.push_str(t);
                k += 1;
            }
        }
    }
    close(&mut out, &mut open);
    out
}

/// A block's cell: its HTML with the changed words marked (`del` on the old side, `ins`
/// on the new), in what holds it (a list item's indent and marker, a quote's bar).
pub fn cell(l: &Leaf, flags: &[bool], tag: &str) -> String {
    let inner = mark(&l.html, flags, tag);
    let mut body = match &l.kind {
        Kind::Para => format!("<p>{inner}</p>"),
        Kind::Heading(n) => format!("<h{n} class=\"md-h\">{inner}</h{n}>"),
        Kind::Footnote => format!("<p class=\"footnote\">{inner}</p>"),
        Kind::Code(_) => format!("<pre class=\"code\"><code>{inner}</code></pre>"),
        Kind::Rule => "<hr>".to_string(),
        Kind::Label(class) => format!("<div class=\"{class}\">{inner}</div>"),
        Kind::Row => format!("<table class=\"rrow\"><tr>{inner}</tr></table>"),
    };
    let marker = match l.marker {
        Some(md::Bullet::Bullet) => Some("•".to_string()),
        Some(md::Bullet::Number(n)) => Some(format!("{n}.")),
        None => None,
    };
    let mut first_item = true;
    for h in l.holders.iter().rev() {
        body = match h {
            Holder::Item => {
                let m = marker
                    .as_ref()
                    .filter(|_| std::mem::take(&mut first_item))
                    .map(|m| format!("<span class=\"rm\">{m}</span>"))
                    .unwrap_or_default();
                first_item = false;
                format!("<div class=\"ri\">{m}{body}</div>")
            }
            Holder::Quote => format!("<div class=\"rq\">{body}</div>"),
            // Its kind in words too: a hunk may hold a line of it without its label.
            Holder::Alert(k) => {
                format!(
                    "<div class=\"rq alert-{0}\" title=\"{0}\">{body}</div>",
                    md::escape(k)
                )
            }
            Holder::Frame => format!("<div class=\"rq rf\">{body}</div>"),
        };
    }
    body
}

/// The rows of a hunk as HTML: inline, an unchanged block once and a changed one's old
/// version over its new; or side by side, old left and new right, in a grid of two
/// columns whose rows keep the two sides level.
pub fn hunk_html(rows: &[Row], side: bool) -> String {
    let mut out = String::from(if side {
        "<div class=\"hunk side\">"
    } else {
        "<div class=\"hunk\">"
    });
    for r in rows {
        let line = |out: &mut String, class: &str, html: &Option<String>| match html {
            Some(h) => {
                let (sign, said) = match class {
                    "delete" => ("−", "removed: "),
                    "insert" => ("+", "added: "),
                    "markup" => ("≈", "only the Markdown changed: "),
                    _ => ("", ""),
                };
                let title = match (class, &r.note) {
                    (_, Some(n)) => format!(" title=\"{}\"", md::escape(n)),
                    ("markup", _) => {
                        " title=\"Only the Markdown changed here (v shows it)\"".to_string()
                    }
                    _ => String::new(),
                };
                // A screen reader hears the sign's title too.
                let said = match (said, &r.note) {
                    ("", _) => String::new(),
                    (s, Some(n)) => format!(
                        "<span class=\"vh\">{}, {}: </span>",
                        s.trim_end_matches(": "),
                        md::escape(&n.replacen("Changed", "changed", 1))
                    ),
                    (s, None) => format!("<span class=\"vh\">{s}</span>"),
                };
                out.push_str(&format!(
                    "<div class=\"dl {class}\"><span class=\"sign\" aria-hidden=\"true\"{title}>{sign}</span><div class=\"dt\">{said}{h}</div></div>"
                ));
            }
            None => out.push_str(&format!(
                "<div class=\"dl none\" aria-hidden=\"true\" title=\"{}\"></div>",
                if class == "delete" {
                    "added"
                } else {
                    "removed"
                }
            )),
        };
        match (r.change, side) {
            (Change::Equal, false) => line(&mut out, "equal", &r.new),
            (Change::Markup, false) => line(&mut out, "markup", &r.new),
            (Change::Changed, false) => {
                if r.old.is_some() {
                    line(&mut out, "delete", &r.old);
                }
                if r.new.is_some() {
                    line(&mut out, "insert", &r.new);
                }
            }
            (Change::Equal, true) => {
                line(&mut out, "equal", &r.old);
                line(&mut out, "equal", &r.new);
            }
            (Change::Markup, true) => {
                line(&mut out, "markup", &r.old);
                line(&mut out, "markup", &r.new);
            }
            (Change::Changed, true) => {
                line(&mut out, "delete", &r.old);
                line(&mut out, "insert", &r.new);
            }
        }
    }
    out.push_str("</div>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="983be35d-4bc8-4267-bde5-059bfafa0adc" type="unittest">
    /// In a rich diff, inline code in an added or removed block drops the code's own
    /// background, which hid the block's tint, and is framed in the block's mark colour,
    /// in either theme (the colours are the theme's variables).
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn inline_code_takes_a_changed_blocks_tint() {
        let css = include_str!("../static/tyr.css");
        let rule = |sel: &str| {
            css.lines()
                .find(|l| l.starts_with(&format!("{sel} {{")))
                .unwrap_or_else(|| panic!("no rule for {sel}"))
        };
        assert!(rule("code").contains("background: var(--panel-2)"));
        let ins = rule(".rdiff .dl.insert code");
        assert!(
            ins.contains("background: none;") && ins.contains("var(--mark-ins)"),
            "{ins}"
        );
        let del = rule(".rdiff .dl.delete code");
        assert!(
            del.contains("background: none;") && del.contains("var(--mark-del)"),
            "{del}"
        );
        // The rich diff draws inline code as `code` in the changed block's line.
        let hunks = rows("Read `pos_v2`.\n", "Read `pos_v3`.\n");
        let html = hunk_html(&hunks[0], false);
        assert!(html.contains("class=\"dl insert\""), "{html}");
        assert!(html.contains("<code>"), "{html}");
    }

    fn rows(old: &str, new: &str) -> Vec<Vec<Row>> {
        compare(&md::leaves(old, &()), &md::leaves(new, &()), 3)
    }

    fn changed(hunks: &[Vec<Row>]) -> Vec<&Row> {
        hunks
            .iter()
            .flatten()
            .filter(|r| r.change != Change::Equal)
            .collect()
    }

    /// <tyr-item id="85e4e114-6c57-49d3-994e-79945bb5aa7b" type="unittest">
    /// A block's HTML is read as the browser shows it (tags out, entities one character,
    /// an `&` that starts none a character, a cell's end a blank) and its changed characters are marked inside it, closed and
    /// opened again around every tag, across bold, links and entities.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn marks_go_inside_the_html() {
        let html = "a <strong>b &amp; c</strong> <a href=\"x&amp;y\">d</a>";
        assert_eq!(plain(html), "a b & c d");
        let f = |s: &str| s.chars().map(|c| c == '^').collect::<Vec<bool>>();
        assert_eq!(
            mark(html, &f("  ^^^^^ ^"), "ins"),
            "a <strong><ins class=\"w\">b &amp; c</ins></strong> <a href=\"x&amp;y\"><ins class=\"w\">d</ins></a>"
        );
        // A table row's cells stay apart.
        assert_eq!(plain("<td>1</td><td>2</td>"), "1 2 ");
        assert_eq!(
            mark("<td>1</td><td>2</td>", &f("  ^"), "del"),
            "<td>1</td><td><del class=\"w\">2</del></td>"
        );
        assert_eq!(mark("x", &[], "del"), "x");
        // An `&` that starts no entity is a character, also before wide ones.
        assert_eq!(plain("a & éééééé;"), "a & éééééé;");
    }

    /// <tyr-item id="224af002-0401-442e-8455-c2af7bac3369" type="unittest">
    /// Compared as rich text, a changed word in a paragraph marks that word in the
    /// rendered block, a list item added is one added block (not every later item, nor
    /// a list's numbers), a renumbered list is no change, a heading's new level is a
    /// change without words marked and with a note (also read to a screen reader), an
    /// alert's new kind is named and its changed title marked, emphasis or a link's address changed
    /// is a change of the Markdown alone, a table's changed cell marks that row's cell, and
    /// a changed line of code is a changed line.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn blocks_compare_as_they_read() {
        // A word.
        let h = rows(
            "The brake **shall** engage in 200 ms.\n",
            "The brake **shall** engage in 150 ms.\n",
        );
        let c = changed(&h);
        assert_eq!(c.len(), 1);
        assert_eq!(c[0].change, Change::Changed);
        assert_eq!(
            c[0].new.as_deref(),
            Some(
                "<p>The brake <strong>shall</strong> engage in <ins class=\"w\">150</ins> ms.</p>"
            )
        );
        assert!(
            c[0].old
                .as_deref()
                .unwrap()
                .contains("<del class=\"w\">200</del>")
        );
        assert!(reads_otherwise(&h));
        // A list item inserted: one block, its neighbours unchanged, their numbers their own.
        let h = rows(
            "1. one\n2. two\n3. three\n",
            "1. one\n2. new\n3. two\n4. three\n",
        );
        let c = changed(&h);
        assert_eq!(c.len(), 1, "{h:?}");
        assert!(c[0].old.is_none());
        assert_eq!(
            c[0].new.as_deref(),
            Some("<div class=\"ri\"><span class=\"rm\">2.</span><p>new</p></div>")
        );
        let last = h[0].last().unwrap();
        assert!(last.old.as_deref().unwrap().contains(">3.<"));
        assert!(last.new.as_deref().unwrap().contains(">4.<"));
        // Renumbered: nothing.
        assert!(rows("1. one\n2. two\n", "1. one\n3. two\n").is_empty());
        // A heading's level.
        let h = rows("## Title\n\nText.\n", "### Title\n\nText.\n");
        let c = changed(&h);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].note.as_deref(),
            Some("Changed from heading 2 to heading 3")
        );
        assert!(!c[0].new.as_deref().unwrap().contains("class=\"w\""));
        // A screen reader hears the note too.
        let html = hunk_html(&h[0], false);
        assert!(
            html.contains("<span class=\"vh\">added, changed from heading 2 to heading 3: </span>"),
            "{html}"
        );
        // An alert's kind.
        let h = rows("> [!NOTE]\n> Mind.\n", "> [!WARNING]\n> Mind.\n");
        assert!(
            changed(&h)
                .iter()
                .any(|r| r.note.as_deref() == Some("Changed from note to warning")),
            "{h:?}"
        );
        // An alert's title.
        let h = rows("> [!tip] Old\n> Mind.\n", "> [!tip] New\n> Mind.\n");
        let c = changed(&h);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].new.as_deref(),
            Some(concat!(
                "<div class=\"rq alert-tip\" title=\"tip\"><div class=\"alert-title\">",
                "Tip: <ins class=\"w\">New</ins></div></div>"
            ))
        );
        // The Markdown alone.
        for (a, b) in [
            ("A *b* c.\n", "A **b** c.\n"),
            (
                "See [x](https://a.example.com).\n",
                "See [x](https://b.example.com).\n",
            ),
        ] {
            let h = rows(a, b);
            assert_eq!(changed(&h).len(), 1, "{a}");
            assert_eq!(changed(&h)[0].change, Change::Markup);
            assert!(!reads_otherwise(&h));
        }
        // A table's cell.
        let h = rows(
            "| a | b |\n|---|---|\n| 1 | 2 |\n| 3 | 4 |\n",
            "| a | b |\n|---|---|\n| 1 | 5 |\n| 3 | 4 |\n",
        );
        let c = changed(&h);
        assert_eq!(c.len(), 1);
        assert_eq!(
            c[0].new.as_deref(),
            Some(
                "<table class=\"rrow\"><tr><td>1</td><td><ins class=\"w\">5</ins></td></tr></table>"
            )
        );
        // A line of code.
        let h = rows(
            "```\nlet a = 1;\nlet b = 2;\n```\n",
            "```\nlet a = 1;\nlet b = 3;\n```\n",
        );
        let c = changed(&h);
        assert_eq!(c.len(), 1);
        assert!(
            c[0].new
                .as_deref()
                .unwrap()
                .contains("<ins class=\"w\">3;</ins>")
        );
    }

    /// <tyr-item id="606700a8-037c-4729-8b4b-9565f5a3dfa2" type="unittest">
    /// Inline, a changed block's old version stands over its new and an unchanged one is
    /// shown once; side by side, each row holds the old side and the new, an empty side
    /// where a block was added or removed; changed blocks carry a sign and words read
    /// to a screen reader, a block whose Markdown alone changed the sign ≈.
    /// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hunks_inline_and_side_by_side() {
        let h = rows(
            "Same.\n\nOld word.\n\n*x*\n",
            "Same.\n\nNew word.\n\n**x**\n\nAdded.\n",
        );
        let inline = hunk_html(&h[0], false);
        let count = |s: &str, p: &str| s.matches(p).count();
        assert_eq!(count(&inline, "class=\"dl equal\""), 1);
        assert_eq!(count(&inline, "class=\"dl delete\""), 1);
        assert_eq!(count(&inline, "class=\"dl insert\""), 2);
        assert_eq!(count(&inline, "class=\"dl markup\""), 1);
        assert!(inline.find("Old").unwrap() < inline.find("New").unwrap());
        assert!(inline.contains("<span class=\"vh\">removed: </span>"));
        let side = hunk_html(&h[0], true);
        assert_eq!(count(&side, "class=\"dl "), 8);
        assert_eq!(count(&side, "class=\"dl none\""), 1);
        assert_eq!(count(&side, "≈"), 2);
    }
}
