//! An item's text dealt out to two items (ADR 0064): cut into the pieces a person can give an
//! answer for, each of which stays, goes to the new item or stands in both. Pure text, so that
//! the browser shows what the core writes.

use std::ops::Range;

use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffOp, capture_diff_slices};

use super::split::{Lines, listed, solid, spans, touches};
use crate::diff::strs;
use crate::markdown::{self, BlockKind};

/// Where something of an item goes when it is split: a piece of its text, or a link to it.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    /// With the item, which keeps its key.
    #[default]
    Stays,
    /// To the new item.
    New,
    Both,
}

impl Answer {
    pub fn stays(self) -> bool {
        self != Answer::New
    }

    pub fn goes(self) -> bool {
        self != Answer::Stays
    }
}

/// What a piece is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A sentence of a paragraph, or all of it where it has only one.
    Sentence,
    /// An entry of a list, with its marker and what is nested in it.
    Entry,
    /// All of a table, code, formula, quote, comment or a heading.
    Block,
}

/// A piece of an item's text that goes one way as a whole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Piece {
    pub range: Range<usize>,
    pub kind: Kind,
    /// The number of the paragraph, list or other block it is in: pieces of one stand together.
    pub block: usize,
    /// It ends in a colon, and the entries of a list follow it.
    pub leads: bool,
}

/// The pieces of an item's text `data`, as it is read, in order, without the heading that is its
/// title. Between them is only white space. Nothing that has a start and an end (code, a formula,
/// a link, a reference, bold text) is in two pieces.
pub fn pieces(data: &str) -> Vec<Piece> {
    cut(data, markdown::headings(data).first().map(|h| h.0))
}

/// [`pieces`] of `data`, whose title, if it has one, is on the line `title`.
fn cut(data: &str, title: Option<usize>) -> Vec<Piece> {
    let lines = Lines::of(data);
    let solid = spans(data);
    let mut out: Vec<Piece> = Vec::new();
    let mut lists = Vec::new();
    for (n, b) in markdown::blocks(data).into_iter().enumerate() {
        if title == Some(b.lines.start) {
            continue;
        }
        let r = lines.text(&b.lines);
        let start = r.start + data[r.clone()].len() - data[r.clone()].trim_start().len();
        let range = start..r.start + data[r].trim_end().len();
        let text = matches!(b.kind, BlockKind::Paragraph)
            || b.kind == BlockKind::Html && data[range.clone()].starts_with("<tyr-ref");
        let mut put = |range: Range<usize>, kind: Kind| {
            out.push(Piece {
                range,
                kind,
                block: n,
                leads: false,
            });
        };
        if text {
            let mut from = range.start;
            for (end, next) in ends(&data[range.clone()]) {
                let (end, next) = (range.start + end, range.start + next);
                let inside = |r: &Range<usize>| r.start < next && end < r.end;
                if !solid.iter().any(|(r, _)| inside(r)) {
                    put(from..end, Kind::Sentence);
                    from = next;
                }
            }
            put(from..range.end, Kind::Sentence);
        } else if b.kind == BlockKind::List {
            lists.push(n);
            let mut to = 0;
            for (_, _, r) in listed(data, &lines, &b.lines) {
                // Those nested in the one before go with it.
                if r.start >= to {
                    to = r.end;
                    put(r, Kind::Entry);
                }
            }
        } else {
            put(range, Kind::Block);
        }
    }
    // What a tag or a formula holds together, across blocks too.
    for (r, _) in &solid {
        while let Some(k) =
            (1..out.len()).find(|&k| touches(r, &out[k - 1].range) && touches(r, &out[k].range))
        {
            let next = out.remove(k);
            out[k - 1].range.end = next.range.end;
            out[k - 1].kind = Kind::Block;
        }
    }
    for k in 1..out.len() {
        out[k - 1].leads = out[k - 1].kind == Kind::Sentence
            && data[out[k - 1].range.clone()].ends_with(':')
            && out[k].kind == Kind::Entry;
    }
    out
}

/// Where the sentences of a paragraph end and the next ones start: after `.`, `!` or `?`, with
/// the quotation marks and brackets that close there, before white space and a capital letter or
/// a reference.
fn ends(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(k) = text[at..].find(['.', '!', '?']) {
        let k = at + k;
        let rest = text[k..].trim_start_matches(['.', '!', '?']);
        let rest = rest.trim_start_matches(['"', '\'', '”', '’', '»', ')', ']', '*', '_', '~']);
        let end = text.len() - rest.len();
        let next = rest.trim_start();
        at = end;
        if next.len() == rest.len() || next.is_empty() {
            continue;
        }
        let opens = |c| "\"'“‘„«([*_~".contains(c);
        let word = next.trim_start_matches(opens);
        if word.starts_with(char::is_uppercase) || word.starts_with("<tyr-ref") {
            out.push((end, text.len() - next.len()));
        }
    }
    out
}

/// The answers of all `pieces`, where some are not given: a piece stays; words that lead a list
/// follow its entries, to the new item with all of them and to both with some.
pub fn answers(pieces: &[Piece], given: &[Option<Answer>]) -> Vec<Answer> {
    let of = |k: usize| given.get(k).copied().flatten();
    (pieces.iter().enumerate())
        .map(|(k, p)| {
            of(k).unwrap_or_else(|| {
                if !p.leads {
                    return Answer::Stays;
                }
                let list = pieces[k + 1].block;
                let entries: Vec<Answer> = (k + 1..pieces.len())
                    .take_while(|&e| pieces[e].block == list)
                    .map(|e| of(e).unwrap_or_default())
                    .collect();
                match entries.iter().all(|a| *a == Answer::New) {
                    true => Answer::New,
                    false if entries.iter().any(|a| a.goes()) => Answer::Both,
                    false => Answer::Stays,
                }
            })
        })
        .collect()
}

/// The entries of the list that piece `k` leads.
fn led(pieces: &[Piece], k: usize) -> Range<usize> {
    match pieces.get(k + 1) {
        Some(next) if pieces[k].leads => {
            let more = pieces[k + 1..].iter().take_while(|p| p.block == next.block);
            k + 1..k + 1 + more.count()
        }
        _ => 0..0,
    }
}

/// The pieces that get an item of their own where each that goes gets one: those on the new
/// one, but for a line that leads some of them, which goes with each ([`alone`]).
pub fn ones(pieces: &[Piece], answers: &[Answer]) -> Vec<usize> {
    let new = |k: usize| answers.get(k) == Some(&Answer::New);
    (0..pieces.len())
        .filter(|&k| new(k) && !led(pieces, k).any(new))
        .collect()
}

/// The answers by which [`deal`] gives the text of the item that piece `one` gets for itself:
/// that piece, all that stands in both, and the line that leads a list, where an entry comes
/// with it.
pub fn alone(pieces: &[Piece], answers: &[Answer], one: usize) -> Vec<Answer> {
    let of = |k: usize| answers.get(k).copied().unwrap_or_default();
    (0..pieces.len())
        .map(|k| {
            let mut entries = led(pieces, k);
            let with = match entries.is_empty() {
                true => of(k) == Answer::Both,
                false => of(k).goes() && entries.any(|e| e == one || of(e) == Answer::Both),
            };
            match k == one || with {
                true => Answer::New,
                false => Answer::Stays,
            }
        })
        .collect()
}

/// The two texts that `data` becomes: what the item keeps, below its title, and what the new one
/// gets. Every piece is in at least one of them, in the order they stood in. `answers` has one
/// for each of `pieces`; a piece without one stays.
pub fn deal(data: &str, pieces: &[Piece], answers: &[Answer]) -> (String, String) {
    let text = |takes: fn(Answer) -> bool| {
        let mut out = String::new();
        let mut last: Option<usize> = None;
        for (k, p) in pieces.iter().enumerate() {
            if !takes(answers.get(k).copied().unwrap_or_default()) {
                continue;
            }
            if let Some(l) = last {
                // As they stood, where they stood together; a list after the line that leads it as
                // its first entry did.
                let leads = pieces[l].leads && pieces[l + 1].block == p.block;
                let first = if leads { l + 1 } else { k };
                let between = &data[pieces[first - 1].range.end..pieces[first].range.start];
                // A title may stand there, which is in neither.
                let near = leads || l + 1 == k || pieces[l].block == p.block;
                out.push_str(match near && between.trim().is_empty() {
                    true => between,
                    false => "\n\n",
                });
            }
            out.push_str(&data[p.range.clone()]);
            last = Some(k);
        }
        out
    };
    (text(Answer::stays), text(Answer::goes))
}

/// Whether `text`, which has no title, reads as the pieces of `data` that `takes` chooses: none
/// became part of another, or something else, by what it stands beside now, and no two lists or
/// paragraphs became one.
pub fn reads_as(
    data: &str,
    pieces_of: &[Piece],
    answers: &[Answer],
    takes: fn(Answer) -> bool,
    text: &str,
) -> bool {
    let of = |text: &str, all: &[Piece]| -> Vec<(Kind, bool, String)> {
        (all.iter().enumerate())
            .map(|(k, p)| {
                let goes_on = k > 0 && all[k - 1].block == p.block;
                (p.kind, goes_on, solid(&text[p.range.clone()]))
            })
            .collect()
    };
    let all: Vec<Piece> = (pieces_of.iter().zip(answers))
        .filter(|(_, a)| takes(**a))
        .map(|(p, _)| p.clone())
        .collect();
    of(data, &all) == of(text, &cut(text, None))
}

/// The words of a text with where each stands, and as they are compared: without the signs
/// around them and in lower case, so that a sentence can be put another way.
fn words(text: &str) -> Vec<(Range<usize>, String)> {
    const OPEN: &str = "([{\"'“‘„«*_`";
    const CLOSE: &str = ".,;:!?)]}\"'”’»*_`…";
    let mut out = Vec::new();
    let mut at = 0;
    for raw in text.split_whitespace() {
        let start = at + text[at..].find(raw).unwrap_or(0);
        at = start + raw.len();
        let word = raw.trim_start_matches(|c| OPEN.contains(c));
        let from = at - word.len();
        let word = word.trim_end_matches(|c| CLOSE.contains(c));
        // The marker of a list or heading, a table's rule.
        let mark = word.chars().all(|c| "-*+|#:".contains(c));
        if !mark {
            out.push((from..from + word.len(), word.to_lowercase()));
        }
    }
    out
}

/// What stands in `data` and in neither of the texts `kept` and `new`, each run of words as it
/// was written. Words that only moved are not among them.
pub fn gone(data: &str, kept: &str, new: &str) -> Vec<String> {
    let was = words(data);
    let key = |w: &[(Range<usize>, String)]| -> Vec<String> {
        w.iter().map(|(_, w)| w.clone()).collect()
    };
    let old = key(&was);
    let mut there = vec![false; old.len()];
    // What each text has besides what stands there in its old order.
    let mut others = Vec::new();
    for text in [kept, new] {
        let now = key(&words(text));
        let mut other = vec![true; now.len()];
        // First to what is found nowhere yet: a word written twice is there twice.
        let open: Vec<usize> = (0..old.len()).filter(|&k| !there[k]).collect();
        let rest: Vec<String> = open.iter().map(|&k| old[k].clone()).collect();
        for op in capture_diff_slices(Algorithm::Myers, &strs(&rest), &strs(&now)) {
            if let DiffOp::Equal { old_index, len, .. } = op {
                (open[old_index..old_index + len].iter()).for_each(|&k| there[k] = true);
            }
        }
        for op in capture_diff_slices(Algorithm::Myers, &strs(&old), &strs(&now)) {
            if let DiffOp::Equal {
                old_index,
                new_index,
                len,
            } = op
            {
                there[old_index..old_index + len].fill(true);
                other[new_index..new_index + len].fill(false);
            }
        }
        let mut run = Vec::new();
        for (w, other) in now.into_iter().zip(other) {
            match other {
                true => run.push(w),
                false => others.push(std::mem::take(&mut run)),
            }
        }
        others.push(run);
    }
    let mut out = Vec::new();
    let mut k = 0;
    while k < old.len() {
        let end = (k..old.len()).find(|&e| there[e]).unwrap_or(old.len());
        if end > k {
            let run = &old[k..end];
            if !(others.iter()).any(|o| o.windows(run.len()).any(|w| w == run)) {
                let text = &data[was[k].0.start..was[end - 1].0.end];
                out.push(text.split_whitespace().collect::<Vec<_>>().join(" "));
            }
        }
        k = end + 1;
    }
    out
}

/// The words of `was` that led a list and stand in `now` without one: a lead-in whose list went.
pub fn leads_nothing(was: &str, now: &str) -> Option<String> {
    let led: Vec<String> = (pieces(was).iter().filter(|p| p.leads))
        .map(|p| solid(&was[p.range.clone()]))
        .collect();
    let all = pieces(now);
    let alone = all.iter().enumerate().find(|(k, p)| {
        let next = all.get(k + 1);
        // Another block it may lead instead: a table, code.
        next.is_none_or(|n| n.kind == Kind::Sentence)
            && p.kind == Kind::Sentence
            && led.contains(&solid(&now[p.range.clone()]))
    });
    let text = &now[alone?.1.range.clone()];
    Some(text.split_whitespace().collect::<Vec<_>>().join(" "))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Texts with all that can be dealt wrongly.
    const TEXTS: &[&str] = &[
        "### Brake temperature alarm\n\nWhen the disc is hotter than 600 °C, the lamp shall go on.\nIt shall log it. The limit is that of SYS-2.",
        "The brake shall be released when:\n- the pedal is released,\n- the actuator fails:\n  1. at once\n  2. after 5 ms,\n\n  whatever comes first,\n- the supply is below 9 V.\n\nThe release takes 50 ms.",
        "Modes:\n1) One\n1) Two. Three\n2) Four\n\n| a | b |\n|---|---|\n| 1. X | 2 |\n\nAfter it. Done!",
        "See <tyr-ref target=\"a\">[SW 1. Start](x.md)</tyr-ref>. <tyr-ref target=\"b\">SW-2</tyr-ref> says more. **Bold. Too.** *It* is so. (Really.) \"Yes.\" Is it?",
        "The force is $F = 1. A$ here. Then:\n\n$$\na. B\n\nc\n$$\n\nWhere `x. Y` is `1`. See [the. Doc][d].\n\n[d]: a.md\n\n> A quote. Of two.\n> Lines.",
        "T\n===\n\n<!-- a comment. Of\n\ntwo -->\n\nText e.g. this, approx. 5 V. 10 is not one. Å is.\n\n```c\nx = 1; /* A. B */\n\ny = 2;\n```\n\n    indented. Code\n\n***\n\nEnd[^1].\n\n[^1]: A note. More.",
        "<tyr-list query=\"a. B\">\n\n- one\n- two\n\n</tyr-list>\n\n#### Sub. Title\n\n第一句。第二句。 ÄR det? Ja.",
        "",
        "one",
    ];

    fn texts() -> Vec<String> {
        let mut out: Vec<String> = TEXTS.iter().map(|t| t.to_string()).collect();
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for name in ["brake", "tractor", "markdown", "wiper-vehicle"] {
            let access = crate::api::Access::ReadOnly;
            let ws = crate::api::Workspace::open(&root.join(name), access).unwrap();
            out.extend(ws.project().items.iter().map(|it| it.data.clone()));
        }
        out
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c801" type="unittest">
    /// Every word of a text is in a piece, once and in order, and nothing with a start and an end
    /// is in two; however the pieces are dealt, each word is in the text of an item it was dealt
    /// to as often as there and in no other, for lists, tables, references, formulas, code,
    /// comments and every item of the examples.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_word_is_dealt() {
        use Answer::*;
        for data in texts() {
            let all = pieces(&data);
            let mut at = 0;
            let title = (markdown::headings(&data).first()).map_or(String::new(), |h| h.2.clone());
            let mut between = String::new();
            for p in &all {
                assert!(p.range.start >= at && !p.range.is_empty(), "{data}");
                between.push_str(&data[at..p.range.start]);
                at = p.range.end;
            }
            between.push_str(&data[at..]);
            let between = solid(&between).replace(['#', '='], "");
            assert_eq!(between, solid(&title).replace(['#', '='], ""), "{data}");
            for (r, _) in spans(&data) {
                let holding = all.iter().filter(|p| touches(&r, &p.range)).count();
                assert!(holding <= 1, "{:?} in {data}", &data[r]);
            }
            for seed in 0..40usize {
                let of = |k: usize| [Stays, New, Both][(k * 7 + seed * (k + 3) / 2 + seed) % 3];
                let given: Vec<Answer> = (0..all.len()).map(of).collect();
                let (kept, new) = deal(&data, &all, &given);
                for (text, takes) in [
                    (kept, Answer::stays as fn(Answer) -> bool),
                    (new, Answer::goes),
                ] {
                    let due: String = (all.iter().zip(&given))
                        .filter(|(_, a)| takes(**a))
                        .map(|(p, _)| solid(&data[p.range.clone()]))
                        .collect();
                    assert_eq!(solid(&text), due, "{given:?} of {data}");
                }
            }
            // All that stays is as it was, and sentences go alone.
            let (kept, new) = deal(&data, &all, &[]);
            assert!(
                reads_as(&data, &all, &vec![Stays; all.len()], Answer::stays, &kept),
                "{data}"
            );
            for k in (0..all.len()).filter(|&k| all[k].kind == Kind::Sentence) {
                let mut one = vec![Stays; all.len()];
                one[k] = New;
                let (_, new) = deal(&data, &all, &one);
                assert!(
                    reads_as(&data, &all, &one, Answer::goes, &new),
                    "{new} of {data}"
                );
            }
            let leads = data.starts_with('#');
            assert!(new.is_empty(), "{data}");
            assert!(!leads || data.trim_end().ends_with(&kept), "{data}");
        }
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c802" type="unittest">
    /// A sentence ends before a capital, also after a bracket or bold text and before a
    /// reference, and not in a number, an abbreviation, code, a link or a formula; an entry
    /// of a list has what is nested in it; a table, a quote, code and a comment are one
    /// piece each, and the title is none.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_piece_is() {
        let of = |n: usize| -> Vec<&str> {
            (pieces(TEXTS[n]).iter())
                .map(|p| &TEXTS[n][p.range.clone()])
                .collect()
        };
        assert_eq!(
            of(0),
            [
                "When the disc is hotter than 600 °C, the lamp shall go on.",
                "It shall log it.",
                "The limit is that of SYS-2."
            ]
        );
        assert_eq!(
            of(1),
            [
                "The brake shall be released when:",
                "- the pedal is released,",
                "- the actuator fails:\n  1. at once\n  2. after 5 ms,\n\n  whatever comes first,",
                "- the supply is below 9 V.",
                "The release takes 50 ms."
            ]
        );
        assert_eq!(
            of(2),
            [
                "Modes:",
                "1) One",
                "1) Two. Three",
                "2) Four",
                "| a | b |\n|---|---|\n| 1. X | 2 |",
                "After it.",
                "Done!"
            ]
        );
        assert_eq!(
            of(3),
            [
                "See <tyr-ref target=\"a\">[SW 1. Start](x.md)</tyr-ref>.",
                "<tyr-ref target=\"b\">SW-2</tyr-ref> says more.",
                "**Bold. Too.**",
                "*It* is so.",
                "(Really.)",
                "\"Yes.\"",
                "Is it?"
            ]
        );
        assert_eq!(of(5)[1], "Text e.g. this, approx. 5 V. 10 is not one.");
        assert_eq!(
            of(6)[0],
            "<tyr-list query=\"a. B\">\n\n- one\n- two\n\n</tyr-list>"
        );
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c803" type="unittest">
    /// Words that lead a list follow its entries until they get an answer of their own: with
    /// all of them to the new item, with some to both; every other piece stays. The entries
    /// dealt apart from each other stay a list below their words.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_lead_in_follows_its_list() {
        use Answer::*;
        let data = TEXTS[1];
        let all = pieces(data);
        assert_eq!(
            all.iter().map(|p| p.leads).collect::<Vec<_>>(),
            [true, false, false, false, false]
        );
        let lead = |given: &[Option<Answer>]| answers(&all, given)[0];
        assert_eq!(answers(&all, &[]), [Stays; 5]);
        assert_eq!(lead(&[None, None, None, Some(New)]), Both);
        assert_eq!(lead(&[None, None, None, Some(Both)]), Both);
        let entries = [None, Some(New), Some(New), Some(New)];
        assert_eq!(lead(&entries), New);
        assert_eq!(answers(&all, &entries)[4], Stays);
        assert_eq!(lead(&[Some(Stays), Some(New), Some(New), Some(New)]), Stays);
        let given = answers(&all, &[None, Some(New), None, Some(New), Some(Both)]);
        let (kept, new) = deal(data, &all, &given);
        assert_eq!(
            new,
            "The brake shall be released when:\n- the pedal is released,\n- the supply is below 9 V.\n\nThe release takes 50 ms."
        );
        assert!(kept.starts_with("The brake shall be released when:\n- the actuator"));
        assert!(reads_as(data, &all, &given, Answer::goes, &new));
        assert!(!reads_as(data, &all, &given, Answer::stays, &new));
        // Two lists that would become one, and so be counted on.
        let data = "1. One\n2. Two\n\nMid text.\n\n1. Three";
        let all = pieces(data);
        let given = [Stays, Stays, New, Stays];
        let (kept, _) = deal(data, &all, &given);
        assert!(!reads_as(data, &all, &given, Answer::stays, &kept));
    }

    /// <tyr-item id="703f8e6b-f7b7-4a40-97c1-670011357e8e" type="unittest">
    /// Where each piece that goes gets an item, no other has that piece, and every word
    /// is in the text the item keeps or in one of theirs, however the pieces are dealt. The line
    /// that leads a list is with each of its entries that goes and with no other piece.
    /// <tyr-link type="verifies" target="9643fae3-dcd9-4253-a2fe-6dc9b86a5547"></tyr-link>
    /// </tyr-item>
    #[test]
    fn each_piece_gets_an_item() {
        use Answer::*;
        for data in texts() {
            let all = pieces(&data);
            for seed in 0..40usize {
                let of = |k: usize| [Stays, New, Both][(k * 7 + seed * (k + 3) / 2 + seed) % 3];
                let given: Vec<Answer> = (0..all.len()).map(of).collect();
                let ones = ones(&all, &given);
                let to: Vec<Vec<Answer>> = ones.iter().map(|&k| alone(&all, &given, k)).collect();
                for k in 0..all.len() {
                    let in_new = to.iter().filter(|a| a[k].goes()).count();
                    assert!(given[k].stays() || in_new > 0, "{k} {given:?}: {data}");
                    assert!(given[k].goes() || in_new == 0, "{k} {given:?}: {data}");
                    if ones.contains(&k) && !all[k].leads {
                        assert_eq!(in_new, 1, "{k} {given:?}: {data}");
                    }
                }
            }
        }
        let data = "It goes when:\n- a\n- b\n- c\n\nFast. When:\n- x";
        let all = pieces(data);
        assert_eq!(all.len(), 7);
        let given = [
            None,
            None,
            Some(New),
            Some(New),
            Some(Both),
            Some(New),
            None,
        ];
        let answers = answers(&all, &given);
        assert_eq!(answers[0], Both);
        let ones = ones(&all, &answers);
        assert_eq!(ones, [2, 3, 5]);
        let text = |k: usize| deal(data, &all, &alone(&all, &answers, k)).1;
        assert_eq!(text(2), "It goes when:\n- b\n\nFast.");
        assert_eq!(text(3), "It goes when:\n- c\n\nFast.");
        assert_eq!(text(5), "Fast. When:");
    }

    /// <tyr-item id="3f0b6f3e-7f0b-4a4e-8f39-51d2f4a9c804" type="unittest">
    /// Words of a text that are in neither of the two made of it are named as they were
    /// written, a number or `not` that one text has elsewhere too; words put another way, moved
    /// or with other signs around them are not. A lead-in is named where its list went.
    /// <tyr-link type="verifies" target="2073e7e4-ca68-4b7a-994b-c38a53f51cfa"></tyr-link>
    /// </tyr-item>
    #[test]
    fn words_gone_are_named() {
        let was = "The brake shall turn on the lamp and log the temperature within 5 s.";
        let gone = |kept: &str, new: &str| gone(was, kept, new);
        let none: [&str; 0] = [];
        assert_eq!(gone(was, ""), none);
        assert_eq!(
            gone(
                "The brake shall turn on the lamp.",
                "The brake software shall log the temperature within 5 s."
            ),
            ["and"]
        );
        assert_eq!(
            gone("The brake shall turn on the lamp.", "It shall log."),
            ["and", "the temperature within 5 s"]
        );
        // In another order.
        assert_eq!(
            gone(
                "Within 5 s the brake shall turn on the lamp and",
                "log the temperature"
            ),
            none
        );
        let two = "At 5 V it stops. At 5 A it shall not go.";
        assert_eq!(
            super::gone(two, "At 5 V it stops.", "At 7 A it shall go."),
            ["5", "not"]
        );
        let list = "It goes when:\n- a\n- b\n\nMore.";
        let left = |now: &str| leads_nothing(list, now);
        assert_eq!(
            left("It goes when:\n\nMore.").as_deref(),
            Some("It goes when:")
        );
        assert_eq!(left("It goes when:").as_deref(), Some("It goes when:"));
        assert_eq!(left("It goes when:\n- b\n\nMore."), None);
        assert_eq!(left("More."), None);
        assert_eq!(
            leads_nothing("It goes when:\n\nMore.", "It goes when:"),
            None
        );
    }
}
