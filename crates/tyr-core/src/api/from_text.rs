//! Items made from a document's text, and turned back into text, between two versions of
//! a Markdown file (ADR 0039, "Made from the text, in diffs"): an item added where its text
//! stood as prose in the version compared with, or removed where its text stays as prose.
//! `diff`, `log`, `impact` and `report` mark such an item (`prose`) and diff its text
//! against that prose.

use std::collections::{HashMap, HashSet};
use std::ops::Range;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use similar::{Algorithm, DiffOp, capture_diff_slices};

use crate::markdown::{BlockKind, blocks};
use crate::model::Model;
use crate::scan::Item;

/// The item's text stood as prose in the same file before (added: made from the text,
/// `create --prose`) or stays there as prose (removed: turned back into text,
/// `delete --keep-text`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
pub struct Prose {
    /// Words of the text removed and added on the way (0 and 0: wording unchanged); a
    /// title heading the item added is not counted.
    pub removed: usize,
    pub added: usize,
    /// The title heading the item added (`create --title`), as written.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
}

impl Prose {
    /// What happened, as every front end names it in a row of changes: "made from the
    /// text" (`added`: the item was added) or "turned back into text" (removed).
    pub fn what(added: bool) -> &'static str {
        match added {
            true => "made from the text",
            false => "turned back into text",
        }
    }

    /// In a row of changes, as every front end marks it: "(made from the text)",
    /// "(turned back into text)".
    pub fn row(added: bool) -> String {
        format!("({})", Prose::what(added))
    }

    /// In words, as every front end says it under the item: "made from the text, wording
    /// unchanged", "made from the text, 2 words changed, title added", "turned back into
    /// text, …". `added`: the item was added (else removed).
    pub fn describe(&self, added: bool) -> String {
        let mut out = format!("{}, ", Prose::what(added));
        match self.removed.max(self.added) {
            0 => out.push_str("wording unchanged"),
            1 => out.push_str("1 word changed"),
            n => out.push_str(&format!("{n} words changed")),
        }
        if self.title.is_some() {
            out.push_str(", title added");
        }
        out
    }

    /// Whether the item's text differs from the prose: words or a title.
    pub fn differs(&self) -> bool {
        self.removed + self.added > 0 || self.title.is_some()
    }
}

/// An item's text found as prose: the marks, and the prose as it stands, the other side of
/// the item's text diff.
#[derive(Debug, Clone)]
pub(super) struct Found {
    pub(super) prose: Prose,
    pub(super) text: String,
}

/// Above this many candidate blocks in one file only exact matches count: a near match
/// costs a word diff per item and run of candidates.
const NEAR_LIMIT: usize = 200;

/// Items made from the text at most this many together (split by hand first).
const GROUP_MAX: usize = 8;

/// Items made together are looked for only up to this many candidate blocks in one file,
/// and this many items not matched alone: a search over groups and runs.
const GROUP_LIMIT: usize = 50;
const GROUP_ITEMS: usize = 20;

/// A block of a version's prose.
struct Block {
    /// Its lines in the version (0-based, end exclusive).
    lines: Range<usize>,
    /// Only blank lines stand between it and the prose block before it (no item).
    follows: bool,
    /// Its words, whitespace left out.
    norm: String,
}

/// The words of `text`, without whitespace or a byte order mark.
fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| c.is_whitespace() || c == '\u{feff}')
        .filter(|w| !w.is_empty())
}

fn norm(text: &str) -> String {
    words(text).collect::<Vec<_>>().join(" ")
}

/// The blocks of the prose of `text` (a version of the Markdown file `rel`); `None` when
/// the file is not Markdown.
fn prose_blocks<'t>(model: &Model, rel: &str, text: &'t str) -> Option<(Vec<&'t str>, Vec<Block>)> {
    let masked = crate::edit::prose_text(model, &model.root.join(rel), text.to_string())?;
    let lines: Vec<&str> = text.lines().collect();
    let masked_lines: Vec<&str> = masked.lines().collect();
    let mut out: Vec<Block> = Vec::new();
    for b in blocks(&masked) {
        let norm = norm(&masked_lines[b.lines.clone()].join("\n"));
        if b.kind == BlockKind::FrontMatter || norm.is_empty() {
            continue;
        }
        let from = out.last().map_or(b.lines.start, |p| p.lines.end);
        let follows =
            (from..b.lines.start).all(|k| lines.get(k).is_none_or(|l| l.trim().is_empty()));
        out.push(Block {
            norm,
            lines: b.lines,
            follows,
        });
    }
    Some((lines, out))
}

/// An item's text as blocks: the title heading it added (when `title_from` does not hold
/// it) apart, as written, and the rest's words.
struct Text<'a> {
    title: Option<String>,
    /// The text without the title.
    body: &'a str,
    blocks: Vec<String>,
    line: usize,
}

fn item_text<'a>(it: &'a Item, prose: Option<&HashSet<&str>>) -> Text<'a> {
    let data = it.data.as_str();
    let all = blocks(data);
    let lines: Vec<&str> = data.lines().collect();
    let mut body = data;
    let mut title = None;
    let mut skip = 0;
    if let (Some(prose), Some(first)) = (prose, all.first())
        && matches!(first.kind, BlockKind::Heading(_))
        && all.len() > 1
    {
        let heading = lines[first.lines.clone()].join("\n");
        if !prose.contains(norm(&heading).as_str()) {
            title = Some(heading.trim().to_string());
            skip = 1;
            // The body starts at the next block's first line.
            let at = (data.split_inclusive('\n'))
                .take(all[1].lines.start)
                .map(str::len)
                .sum::<usize>();
            body = &data[at..];
        }
    }
    Text {
        title,
        body,
        blocks: all[skip..]
            .iter()
            .map(|b| norm(&lines[b.lines.clone()].join("\n")))
            .filter(|n| !n.is_empty())
            .collect(),
        line: it.line,
    }
}

/// The words kept, removed and added between two word lists.
fn count(a: &[&str], b: &[&str]) -> (usize, usize, usize) {
    let mut kept = 0;
    for op in capture_diff_slices(Algorithm::Myers, a, b) {
        if let DiffOp::Equal { len, .. } = op {
            kept += len;
        }
    }
    (kept, a.len() - kept, b.len() - kept)
}

/// Whether texts of `a` and `b` words could be close enough: two thirds of the longer at
/// most the shorter. Checked before a word diff.
fn sized(a: usize, b: usize) -> bool {
    a * 3 >= b * 2 && b * 3 >= a * 2
}

/// Whether `kept` words are close enough: two thirds of both sides at least.
fn close(kept: usize, a: usize, b: usize) -> bool {
    kept * 3 >= a * 2 && kept * 3 >= b * 2 && kept > 0
}

/// Runs of `cands` (indexes into the prose blocks `blocks`) that are adjacent prose
/// blocks, with no item between them, unused, of `n` blocks, by their first candidate.
fn runs<'a>(
    blocks: &'a [Block],
    cands: &'a [usize],
    used: &'a [bool],
    n: usize,
) -> impl Iterator<Item = usize> + 'a {
    let ok = move |s: usize| {
        s + n <= cands.len()
            && (s..s + n).all(|k| !used[k])
            && (s + 1..s + n).all(|k| cands[k] == cands[k - 1] + 1 && blocks[cands[k]].follows)
    };
    (0..cands.len()).filter(move |&s| ok(s))
}

/// A version of a file: its text and the items in it.
pub(super) type Version<'a> = (&'a str, &'a [Item]);

/// The lines of `v` outside its items, each with how often it stands there.
fn outside<'a>(v: Version<'a>) -> HashMap<&'a str, usize> {
    let lines: Vec<&str> = v.0.lines().collect();
    // How many items begin at each line (1-based) less how many ended before it: the sum
    // up to a line is how many items it is in, without a look at every item per line.
    let mut change = vec![0i32; lines.len() + 2];
    for it in v.1 {
        #[cfg(test)]
        crate::growth::step();
        change[it.line.min(lines.len() + 1)] += 1;
        change[(it.end_line + 1).min(lines.len() + 1)] -= 1;
    }
    let mut out: HashMap<&str, usize> = HashMap::new();
    let mut inside = 0;
    for (line, change) in lines.iter().zip(&change[1..]) {
        inside += change;
        if inside == 0 {
            *out.entry(line.trim()).or_default() += 1;
        }
    }
    out
}

/// Whether an item of `items` may stand in `other` closely enough, before the two versions
/// are read as Markdown. The prose an item may match stands outside the items of `other`
/// and no longer does in `this` (it went into the item), and a match keeps two thirds of
/// an item's words (of a group's, so of one of its items' at least): those words are
/// words of the lines outside `other`'s items that `this` has fewer of outside its own.
/// Most changes that add items add new text: this answers for them at the cost of a look
/// at the lines.
fn may_match(this: Version, other: Version, items: &[&Item]) -> bool {
    let here = outside(this);
    let mut gone: HashSet<&str> = HashSet::new();
    for (line, n) in outside(other) {
        if here.get(line).copied().unwrap_or(0) < n {
            gone.extend(words(line));
        }
    }
    if gone.is_empty() {
        return false;
    }
    let close = |text: &str| {
        let (mut all, mut found) = (0, 0);
        for w in words(text) {
            all += 1;
            found += usize::from(gone.contains(w));
        }
        all > 0 && found * 3 >= all * 2
    };
    // A title heading the item added is not matched: its words may be new.
    items.iter().any(|it| {
        let body = match it.data.starts_with('#') {
            true => it.data.split_once('\n').map_or("", |x| x.1),
            false => &it.data,
        };
        close(&it.data) || close(body)
    })
}

/// The prose of `other` (the version without the items) that `items` of `this` (the
/// version with them) were made of or turned into: each item's id with what was found.
/// `made`: the items were added (else removed: turned back into text). A text counts when
/// its blocks equal a run of the prose blocks that are prose in `other` only, compared
/// without whitespace differences, or keep two thirds of the words of both; several items
/// made from one block count together.
pub(super) fn matches(
    model: &Model,
    rel: &str,
    this: Version,
    other: Version,
    items: &[&Item],
    made: bool,
) -> HashMap<String, Found> {
    let mut out = HashMap::new();
    let markdown =
        (model.file_type_for(&model.root.join(rel))).is_some_and(|f| f.layout().markdown);
    if items.is_empty() || !markdown || !may_match(this, other, items) {
        return out;
    }
    let (this, other) = (this.0, other.0);
    let Some((other_lines, other_blocks)) = prose_blocks(model, rel, other) else {
        return out;
    };
    let Some((_, this_blocks)) = prose_blocks(model, rel, this) else {
        return out;
    };
    // The blocks that are prose only in `other`: the ones the items took (or became).
    let mut here: HashMap<&str, usize> = HashMap::new();
    for b in &this_blocks {
        *here.entry(b.norm.as_str()).or_default() += 1;
    }
    let mut cands = Vec::new();
    for (k, b) in other_blocks.iter().enumerate() {
        match here.get_mut(b.norm.as_str()) {
            Some(n) if *n > 0 => *n -= 1,
            _ => cands.push(k),
        }
    }
    if cands.is_empty() {
        return out;
    }
    // A title the item added is a heading not among the prose it was made of.
    let all: HashSet<&str> = cands
        .iter()
        .map(|&k| other_blocks[k].norm.as_str())
        .collect();
    let texts: Vec<Text> = items
        .iter()
        .map(|it| item_text(it, made.then_some(&all)))
        .collect();
    let mut used = vec![false; cands.len()];
    let mut done = vec![false; items.len()];
    let line_of = |s: usize| other_blocks[cands[s]].lines.start + 1;
    let raw = |s: usize, n: usize| -> String {
        let r = other_blocks[cands[s]].lines.start..other_blocks[cands[s + n - 1]].lines.end;
        other_lines[r]
            .join("\n")
            .trim_start_matches('\u{feff}')
            .to_string()
    };
    let mut found = |i: usize, s: usize, n: usize, removed, added, used: &mut [bool]| {
        for u in &mut used[s..s + n] {
            *u = true;
        }
        let (removed, added) = if made {
            (removed, added)
        } else {
            (added, removed)
        };
        out.insert(
            items[i].id.clone(),
            Found {
                prose: Prose {
                    removed,
                    added,
                    title: texts[i].title.clone(),
                },
                text: raw(s, n),
            },
        );
    };

    // The same words: the run nearest the item.
    for (i, t) in texts.iter().enumerate() {
        let n = t.blocks.len();
        let best = runs(&other_blocks, &cands, &used, n)
            .filter(|&s| (0..n).all(|k| other_blocks[cands[s + k]].norm == t.blocks[k]))
            .min_by_key(|&s| line_of(s).abs_diff(t.line));
        if let (Some(s), true) = (best, n > 0) {
            found(i, s, n, 0, 0, &mut used);
            done[i] = true;
        }
    }
    if cands.len() > NEAR_LIMIT || done.iter().all(|d| *d) {
        return out;
    }

    // Nearly the same words: as many blocks, the fewest words changed.
    let cand_words: Vec<Vec<&str>> = cands
        .iter()
        .map(|&k| other_blocks[k].norm.split(' ').collect())
        .collect();
    let run_words = |s: usize, n: usize| -> Vec<&str> {
        cand_words[s..s + n].iter().flatten().copied().collect()
    };
    // Words before each candidate, to size a run without building it.
    let mut before = vec![0];
    for w in &cand_words {
        before.push(before.last().copied().unwrap_or(0) + w.len());
    }
    let run_len = |s: usize, n: usize| before[s + n] - before[s];
    for (i, t) in texts.iter().enumerate() {
        if done[i] || t.blocks.is_empty() {
            continue;
        }
        let n = t.blocks.len();
        let b: Vec<&str> = t.blocks.iter().flat_map(|x| x.split(' ')).collect();
        let best = runs(&other_blocks, &cands, &used, n)
            .filter(|&s| sized(run_len(s, n), b.len()))
            .filter_map(|s| {
                let a = run_words(s, n);
                let (kept, removed, added) = count(&a, &b);
                close(kept, a.len(), b.len()).then_some((
                    removed + added,
                    line_of(s).abs_diff(t.line),
                    s,
                    removed,
                    added,
                ))
            })
            .min();
        if let Some((_, _, s, removed, added)) = best {
            found(i, s, n, removed, added, &mut used);
            done[i] = true;
        }
    }
    let left = done.iter().filter(|d| !**d).count();
    if !made || cands.len() > GROUP_LIMIT || left > GROUP_ITEMS {
        return out;
    }

    // Several items made from one block, split by hand: items next to each other, their
    // words together against a run.
    let group_words = |g: Range<usize>| -> (Vec<&str>, Vec<usize>) {
        let mut words = Vec::new();
        let mut owner = Vec::new();
        for k in g.clone() {
            for x in &texts[k].blocks {
                words.extend(x.split(' '));
            }
            owner.resize(words.len(), k - g.start);
        }
        (words, owner)
    };
    let mut i = 0;
    while i < items.len() {
        // (words changed, items, first candidate, blocks)
        let mut best: Option<(usize, usize, usize, usize)> = None;
        for size in 2..=GROUP_MAX.min(items.len() - i) {
            let group = i..i + size;
            if group.clone().any(|g| done[g] || texts[g].blocks.is_empty()) {
                break;
            }
            let (b, _) = group_words(group.clone());
            let blocks: usize = group.map(|g| texts[g].blocks.len()).sum();
            for n in 1..=blocks.min(cands.len()) {
                for s in runs(&other_blocks, &cands, &used, n) {
                    if !sized(run_len(s, n), b.len()) {
                        continue;
                    }
                    let a = run_words(s, n);
                    let (kept, removed, added) = count(&a, &b);
                    if close(kept, a.len(), b.len()) && best.is_none_or(|x| removed + added < x.0) {
                        best = Some((removed + added, size, s, n));
                    }
                }
            }
        }
        let Some((_, size, s, n)) = best else {
            i += 1;
            continue;
        };
        let a = run_words(s, n);
        let (b, owner) = group_words(i..i + size);
        let ops = capture_diff_slices(Algorithm::Myers, &a, &b);
        let (counts, olds) = split(&ops, &a, &owner, &texts[i..i + size]);
        for u in &mut used[s..s + n] {
            *u = true;
        }
        for (g, ((removed, added), text)) in counts.into_iter().zip(olds).enumerate() {
            out.insert(
                items[i + g].id.clone(),
                Found {
                    prose: Prose {
                        removed,
                        added,
                        title: texts[i + g].title.clone(),
                    },
                    text,
                },
            );
            done[i + g] = true;
        }
        i += size;
    }
    out
}

/// A group's word diff `ops` (prose words `a` against the items' words, item `owner[j]`
/// holding word j) split by item: each item's words removed and added, and its prose (its
/// own text with the words removed put back, the words added left out). Words removed
/// between two items, or before the first, go to the item after them; after the last, to
/// the last.
fn split(
    ops: &[DiffOp],
    a: &[&str],
    owner: &[usize],
    texts: &[Text],
) -> (Vec<(usize, usize)>, Vec<String>) {
    let size = texts.len();
    let mut counts = vec![(0, 0); size];
    // Per item, its words in order: (kept or added: index into its own words) or removed.
    enum W<'a> {
        Own(usize, bool),
        Removed(&'a str),
    }
    let mut seq: Vec<Vec<W>> = (0..size).map(|_| Vec::new()).collect();
    let start: Vec<usize> = (0..size)
        .map(|g| owner.iter().position(|&o| o == g).unwrap_or(0))
        .collect();
    let at = |j: usize| owner.get(j).copied().unwrap_or(size - 1);
    for op in ops {
        match *op {
            DiffOp::Equal { new_index, len, .. } => {
                for j in new_index..new_index + len {
                    seq[at(j)].push(W::Own(j - start[at(j)], true));
                }
            }
            DiffOp::Insert {
                new_index, new_len, ..
            } => {
                for j in new_index..new_index + new_len {
                    counts[at(j)].1 += 1;
                    seq[at(j)].push(W::Own(j - start[at(j)], false));
                }
            }
            DiffOp::Delete {
                old_index,
                old_len,
                new_index,
            } => {
                for w in &a[old_index..old_index + old_len] {
                    counts[at(new_index)].0 += 1;
                    seq[at(new_index)].push(W::Removed(w));
                }
            }
            DiffOp::Replace {
                old_index,
                old_len,
                new_index,
                new_len,
            } => {
                for w in &a[old_index..old_index + old_len] {
                    counts[at(new_index)].0 += 1;
                    seq[at(new_index)].push(W::Removed(w));
                }
                for j in new_index..new_index + new_len {
                    counts[at(j)].1 += 1;
                    seq[at(j)].push(W::Own(j - start[at(j)], false));
                }
            }
        }
    }
    // The prose of each item, laid out as its own text: its words with the whitespace
    // after them, the words removed put back, the words added left out.
    let olds = (0..size)
        .map(|g| {
            let spaced = spaced(texts[g].body);
            let mut s = String::new();
            for w in &seq[g] {
                match w {
                    W::Own(k, true) => {
                        if let Some((word, space)) = spaced.get(*k) {
                            s.push_str(word);
                            s.push_str(space);
                        }
                    }
                    W::Own(_, false) => {}
                    W::Removed(word) => {
                        s.push_str(word);
                        s.push(' ');
                    }
                }
            }
            s.trim_end().to_string()
        })
        .collect();
    (counts, olds)
}

/// Each word of `text` with the whitespace after it.
fn spaced(text: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = text.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
    while !rest.is_empty() {
        let w = rest
            .find(|c: char| c.is_whitespace() || c == '\u{feff}')
            .unwrap_or(rest.len());
        let after = &rest[w..];
        let s = after
            .find(|c: char| !(c.is_whitespace() || c == '\u{feff}'))
            .unwrap_or(after.len());
        out.push((&rest[..w], &after[..s]));
        rest = &after[s..];
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: &str = "items:\n  - name: req\n";

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// `text` as the item `n` would hold it in a Markdown file.
    fn item(n: usize, text: &str) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"{}\" type=\"req\">\n```\n\n{text}\n\n```xml tyr\n</tyr-item>\n```\n",
            id(n)
        )
    }

    /// Words removed and added, the title and the prose's text.
    type Marks = (usize, usize, Option<String>, String);

    /// What `matches` finds for the items of `with` (the version holding them) against
    /// `without`, by item number: (removed, added, title, the prose's text).
    fn found(without: &str, with: &str, made: bool) -> Vec<(usize, Option<Marks>)> {
        let d = tempfile::tempdir().unwrap();
        let model = Model::from_str(MODEL, d.path(), &d.path().join("tyr-model.yaml")).unwrap();
        let scan = crate::scan::scan_text(&model, &d.path().join("r.md"), "r.md", with).unwrap();
        let items: Vec<&Item> = scan.items.iter().collect();
        let before = crate::scan::scan_text(&model, &d.path().join("r.md"), "r.md", without)
            .unwrap()
            .items;
        let m = matches(
            &model,
            "r.md",
            (with, &scan.items),
            (without, &before),
            &items,
            made,
        );
        (scan.items.iter())
            .map(|it| {
                let n = usize::from_str_radix(&it.id[..8], 16).unwrap();
                let f = m.get(&it.id).map(|f| {
                    let p = &f.prose;
                    (p.removed, p.added, p.title.clone(), f.text.clone())
                });
                (n, f)
            })
            .collect()
    }

    const ONE: &str = "The brake shall hold the car on a slope.";
    const TWO: &str = "The brake shall release the hold within 300 ms.";
    const THREE: &str = "The release shall be smooth, so that the vehicle does not jerk.";

    /// <tyr-item id="43a3442b-8ae7-44eb-b00e-60c7f92077c7" type="unittest">
    /// An item added where its text stood as prose in the file is found with the prose:
    /// the same words (wrapped otherwise too), a title heading added, a word changed; not
    /// past two thirds of the words kept, nor where the text was not prose before; the
    /// run nearest the item where a paragraph stands twice; two items made from one
    /// paragraph split by hand, together; not two paragraphs with an item between them; a
    /// title that is a heading elsewhere too; CRLF and a byte order mark; a file rewritten
    /// while items are added, at once; and an item turned back into text, the other way.
    /// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
    /// </tyr-item>
    #[test]
    fn made_from_the_text() {
        let base = format!("# Doc\n\n{ONE}\n\n{TWO}\n\n{THREE}\n");
        let none = |r: Vec<(usize, Option<_>)>| r.into_iter().all(|(_, f)| f.is_none());
        // One paragraph, unchanged.
        let with = format!("# Doc\n\n{}\n{TWO}\n\n{THREE}\n", item(1, ONE));
        assert_eq!(
            found(&base, &with, true),
            [(1, Some((0, 0, None, ONE.to_string())))]
        );
        // Wrapped otherwise: the same words.
        let wrapped = ONE.replace(" on ", "\non ");
        let with = format!("# Doc\n\n{}\n{TWO}\n\n{THREE}\n", item(1, &wrapped));
        assert_eq!(found(&base, &with, true)[0].1.as_ref().unwrap().0, 0);
        // Two paragraphs with a title added.
        let with = format!(
            "# Doc\n\n{ONE}\n\n{}",
            item(2, &format!("### Hold release\n\n{TWO}\n\n{THREE}"))
        );
        assert_eq!(
            found(&base, &with, true),
            [(
                2,
                Some((
                    0,
                    0,
                    Some("### Hold release".into()),
                    format!("{TWO}\n\n{THREE}")
                ))
            )]
        );
        // One word changed.
        let with = format!(
            "# Doc\n\n{ONE}\n\n{}\n{THREE}\n",
            item(3, &TWO.replace("300", "250"))
        );
        assert_eq!(
            found(&base, &with, true),
            [(3, Some((1, 1, None, TWO.to_string())))]
        );
        // Rewritten past the tolerance: only added.
        let with = format!(
            "# Doc\n\n{ONE}\n\n{}\n{THREE}\n",
            item(4, "The hold ends 250 ms after the accelerator is pressed.")
        );
        assert!(none(found(&base, &with, true)));
        // Its text was not prose before (a new paragraph kept the old one).
        let with = format!("{base}\n{}", item(5, ONE));
        assert!(none(found(&base, &with, true)));
        // The same paragraph twice (wrapped otherwise): the one nearest the item.
        let twice = format!("{ONE}\n\n{TWO}\n\n{THREE}\n\n{wrapped}\n");
        let last = format!("{TWO}\n\n{THREE}\n\n{}", item(6, ONE));
        assert_eq!(found(&twice, &last, true)[0].1.as_ref().unwrap().3, wrapped);
        let first = format!("{}\n{TWO}\n\n{THREE}\n", item(6, ONE));
        assert_eq!(found(&twice, &first, true)[0].1.as_ref().unwrap().3, ONE);
        // Two items of one paragraph split by hand: together, the words between them to
        // the second.
        let joined = format!("{TWO} {THREE}");
        let base2 = format!("{ONE}\n\n{joined}\n");
        let with = format!(
            "{ONE}\n\n{}\n{}",
            item(7, TWO),
            item(
                8,
                &format!("Its {}", THREE.replacen("The release", "release", 1))
            )
        );
        assert_eq!(
            found(&base2, &with, true),
            [
                (7, Some((0, 0, None, TWO.to_string()))),
                (
                    8,
                    Some((
                        1,
                        1,
                        None,
                        format!("The {}", THREE.replacen("The release", "release", 1))
                    ))
                )
            ]
        );
        // CRLF and a byte order mark.
        let crlf = |t: &str| format!("\u{feff}{}", t.replace('\n', "\r\n"));
        let with = format!("{}\n{TWO}\n\n{THREE}\n", item(9, ONE));
        let base3 = format!("{ONE}\n\n{TWO}\n\n{THREE}\n");
        assert_eq!(
            found(&crlf(&base3), &crlf(&with), true),
            [(9, Some((0, 0, None, ONE.to_string())))]
        );
        // Two paragraphs with an item between them are not one run.
        let apart = format!("{ONE}\n\n{}\n{TWO}\n", item(20, THREE));
        let with = format!(
            "{}\n{}",
            item(20, THREE),
            item(11, &format!("{ONE}\n\n{TWO}"))
        );
        assert!(none(found(&apart, &with, true)));
        // A title that is also a heading elsewhere in the document is still a title.
        let headed = format!("### Hold\n\n{ONE}\n\n{TWO}\n");
        let with = format!(
            "### Hold\n\n{ONE}\n\n{}",
            item(12, &format!("### Hold\n\n{TWO}"))
        );
        assert_eq!(
            found(&headed, &with, true),
            [(12, Some((0, 0, Some("### Hold".into()), TWO.to_string())))]
        );
        // A file rewritten while items of new text are added: answered at once.
        let many: Vec<String> = (0..190)
            .map(|k| format!("Paragraph {k} of the brake shall hold the car on a slope."))
            .collect();
        let rewritten: Vec<String> = many.iter().map(|p| p.replace("hold", "keep")).collect();
        let new_items: String = (0..40)
            .map(|k| {
                item(
                    100 + k,
                    &format!("Item {k}: the brake shall keep the car still."),
                )
            })
            .collect();
        let t = std::time::Instant::now();
        let r = found(
            &many.join("\n\n"),
            &format!("{}\n\n{new_items}", rewritten.join("\n\n")),
            true,
        );
        assert!(t.elapsed().as_secs() < 5, "{:?}", t.elapsed());
        assert_eq!(r.len(), 40);
        // Turned back into text: the item's version holds it, the other the prose; the
        // words the prose lost are the ones removed.
        let with = format!("# Doc\n\n{ONE}\n\n{}\n{THREE}\n", item(10, TWO));
        let back = format!(
            "# Doc\n\n{ONE}\n\n{}\n\n{THREE}\n",
            TWO.replace(" the hold", "")
        );
        assert_eq!(
            found(&back, &with, false),
            [(10, Some((2, 0, None, TWO.replace(" the hold", ""))))]
        );
    }

    /// <tyr-item id="375eb6b1-b914-438d-9ed3-a6d4a90fc677" type="unittest">
    /// The words every front end shows for an item made from the text or turned back.
    /// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
    /// </tyr-item>
    #[test]
    fn prose_in_words() {
        let p = |removed, added, title: Option<&str>| Prose {
            removed,
            added,
            title: title.map(str::to_string),
        };
        assert_eq!(
            p(0, 0, None).describe(true),
            "made from the text, wording unchanged"
        );
        assert_eq!(
            p(1, 1, None).describe(true),
            "made from the text, 1 word changed"
        );
        assert_eq!(
            p(1, 3, Some("### T")).describe(true),
            "made from the text, 3 words changed, title added"
        );
        assert_eq!(
            p(0, 0, None).describe(false),
            "turned back into text, wording unchanged"
        );
        assert_eq!(Prose::what(true), "made from the text");
        assert_eq!(Prose::what(false), "turned back into text");
        assert_eq!(Prose::row(true), "(made from the text)");
        assert!(!p(0, 0, None).differs() && p(0, 0, Some("# T")).differs());
    }

    mod through_git {
        use crate::api::diff::{DiffArgs, ItemChange, ItemDiff, diff};
        use crate::api::history::{ImpactArgs, LogArgs, impact, log};
        use crate::api::{Access, Workspace};
        use std::path::Path;

        fn has_git() -> bool {
            crate::vcs::command_outside_repository("git")
                .arg("--version")
                .output()
                .is_ok()
        }

        /// Run git in `dir` without the user's configuration or git's environment.
        fn git(dir: &Path, args: &[&str]) {
            let ok = crate::vcs::command_outside_repository("git")
                .args(["-c", "user.name=t", "-c", "user.email=t@example.com"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args)
                .current_dir(dir)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .env("GIT_CONFIG_GLOBAL", dir.join(".no-global-gitconfig"))
                .output()
                .is_ok_and(|o| o.status.success());
            assert!(ok, "git {args:?}");
        }

        /// Every example copied under `to`, each a project.
        fn examples(to: &Path) {
            let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
            let mut dirs = vec![(from, to.to_path_buf())];
            while let Some((a, b)) = dirs.pop() {
                std::fs::create_dir_all(&b).unwrap();
                for f in std::fs::read_dir(&a).unwrap().flatten() {
                    if f.path().is_dir() {
                        dirs.push((f.path(), b.join(f.file_name())));
                    } else {
                        std::fs::copy(f.path(), b.join(f.file_name())).unwrap();
                    }
                }
            }
        }

        fn of<'a>(items: &'a [ItemDiff], key: &str) -> &'a ItemDiff {
            (items.iter())
                .find(|d| d.item.key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("no {key} in {items:?}"))
        }

        const ADDED: &str = concat!(
            "The brake controller shall hold the vehicle at standstill while the driver\n",
            "keeps the brake pedal pressed.\n",
            "\n",
            "The brake controller shall release the hold within 300 ms once the driver\n",
            "presses the accelerator pedal.\n",
            "\n",
            "The release shall be smooth.\n",
            "\n",
            "The brake controller shall log every hold and release.\n",
        );

        /// <tyr-item id="434a7789-7891-45fd-9b1d-37a16a7a7cdc" type="unittest">
        /// Items made of a document's text (one, several in one write, one with a title)
        /// are marked `prose` in `diff`, uncommitted and committed, in `impact` and the
        /// project log, and in the item log's first entry; their text is diffed against
        /// the prose: nothing for the same words, the changed words and the title
        /// otherwise, with `summary` only whether it changed; an item turned back into
        /// text is marked removed so; an item in a file the change added is not marked.
        /// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
        /// </tyr-item>
        #[test]
        fn made_from_the_text_in_diff() {
            if !has_git() {
                eprintln!("git is not installed: skipped");
                return;
            }
            let tmp = tempfile::tempdir().unwrap();
            examples(tmp.path());
            let p = tmp.path().join("brake");
            let p = p.as_path();
            let sys = p.join("requirements/system/brake.md");
            let text = std::fs::read_to_string(&sys).unwrap();
            let intro = "see the repository README.\n";
            std::fs::write(&sys, text.replacen(intro, &format!("{intro}\n{ADDED}"), 1)).unwrap();
            git(p, &["init", "-q"]);
            git(p, &["add", "-A"]);
            git(p, &["commit", "-qm", "First"]);

            let mut ws = Workspace::open(p, Access::ReadWrite).unwrap();
            let make = |ws: &mut Workspace, v: serde_json::Value| {
                let mut a: crate::api::create::CreateArgs = serde_json::from_value(v).unwrap();
                a.item_type = "sys_req".into();
                a.file = Some("requirements/system/brake.md".into());
                crate::api::create::run_any(ws, &a).unwrap();
            };
            let para = |k: usize| ADDED.split("\n\n").nth(k).unwrap().trim_end().to_string();
            make(
                &mut ws,
                serde_json::json!({"prose": para(0), "fields": {"key": "SYS-BRK-3", "asil": "B"}}),
            );
            make(
                &mut ws,
                serde_json::json!({"items": [
                    {"prose": format!("{}\n\n{}", para(1), para(2)), "title": "Hold release", "fields": {"key": "SYS-BRK-4", "asil": "B"}},
                    {"prose": para(3), "fields": {"key": "SYS-BRK-5", "asil": "B"}},
                ]}),
            );
            // An item in a new file, its text the same as one made: not marked.
            std::fs::write(
                p.join("requirements/system/new.md"),
                format!(
                    "# New\n\n```xml tyr\n<tyr-item id=\"0c0f6a6e-1111-4222-8333-444455556666\" type=\"sys_req\" asil=\"B\">\n```\n\n{}\n\n```xml tyr\n</tyr-item>\n```\n",
                    para(3)
                ),
            )
            .unwrap();
            git(p, &["add", "-N", "requirements/system/new.md"]);
            let ws = Workspace::open(p, Access::ReadOnly).unwrap();
            let check = |items: &[ItemDiff]| {
                let one = of(items, "SYS-BRK-3");
                assert_eq!(one.change, ItemChange::Added);
                let pr = one.prose.as_ref().unwrap();
                assert_eq!((pr.removed, pr.added, pr.title.as_deref()), (0, 0, None));
                assert!(one.text.is_none() && !one.text_changed);
                let titled = of(items, "SYS-BRK-4");
                let pr = titled.prose.as_ref().unwrap();
                assert_eq!(pr.title.as_deref(), Some("## Hold release"));
                assert!(of(items, "SYS-BRK-5").prose.is_some());
                let new = items
                    .iter()
                    .find(|d| d.item.file.ends_with("new.md"))
                    .unwrap();
                assert!(new.prose.is_none() && new.text.is_some());
                titled.text.as_ref().map(|t| t.hunks.clone())
            };
            let r = diff(&ws, &DiffArgs::default()).unwrap();
            let hunks = check(&r.items).unwrap();
            let pr = of(&r.items, "SYS-BRK-4").prose.clone().unwrap();
            assert_eq!((pr.removed, pr.added), (0, 0));
            // Only the title and the blank line under it are new.
            let added: Vec<&str> = (hunks.iter())
                .flat_map(|h| h.lines.iter())
                .filter(|l| l.op == crate::diff::Op::Insert)
                .map(|l| l.text.as_str())
                .collect();
            assert_eq!(added, ["## Hold release", ""]);
            let r = diff(
                &ws,
                &DiffArgs {
                    summary: true,
                    ..DiffArgs::default()
                },
            )
            .unwrap();
            assert!(!of(&r.items, "SYS-BRK-3").text_changed);
            assert!(of(&r.items, "SYS-BRK-4").text_changed);
            let i = impact(&ws, &ImpactArgs::default()).unwrap();
            let marked = |c: &[crate::api::history::ChangedItem]| {
                let mut k: Vec<String> = (c.iter())
                    .filter(|c| c.prose.is_some())
                    .filter_map(|c| c.item.key.clone())
                    .collect();
                k.sort();
                k
            };
            assert_eq!(marked(&i.changed), ["SYS-BRK-3", "SYS-BRK-4", "SYS-BRK-5"]);

            // A word changed while making it, then committed.
            let text = std::fs::read_to_string(&sys).unwrap();
            std::fs::write(&sys, text.replacen("within 300 ms", "within 250 ms", 1)).unwrap();
            git(p, &["add", "-A"]);
            git(p, &["commit", "-qm", "Made"]);
            let ws = Workspace::open(p, Access::ReadOnly).unwrap();
            let r = diff(
                &ws,
                &DiffArgs {
                    commit: Some("HEAD".into()),
                    ..DiffArgs::default()
                },
            )
            .unwrap();
            check(&r.items);
            let pr = of(&r.items, "SYS-BRK-4").prose.clone().unwrap();
            assert_eq!((pr.removed, pr.added), (1, 1));
            assert_eq!(
                pr.describe(true),
                "made from the text, 1 word changed, title added"
            );
            let l = log(
                &ws,
                &LogArgs {
                    limit: Some(1),
                    ..LogArgs::default()
                },
            )
            .unwrap();
            assert_eq!(
                marked(&l.commits[0].changed),
                ["SYS-BRK-3", "SYS-BRK-4", "SYS-BRK-5"]
            );
            let l = log(
                &ws,
                &LogArgs {
                    item: Some("SYS-BRK-4".into()),
                    patch: true,
                    ..LogArgs::default()
                },
            )
            .unwrap();
            // The commit that added it (git follows its lines further back, to the prose).
            let first = &l.commits[0];
            let summaries: Vec<_> = (l.commits.iter())
                .map(|c| (&c.commit.summary, c.diffs.len()))
                .collect();
            assert!(
                first.diffs.first().is_some_and(|d| d.prose.is_some()),
                "{summaries:?}"
            );

            // Turned back into text.
            let mut ws = Workspace::open(p, Access::ReadWrite).unwrap();
            crate::api::delete::run(
                &mut ws,
                &serde_json::from_value(
                    serde_json::json!({"items": ["SYS-BRK-3"], "keep_text": true}),
                )
                .unwrap(),
            )
            .unwrap();
            let ws = Workspace::open(p, Access::ReadOnly).unwrap();
            let r = diff(&ws, &DiffArgs::default()).unwrap();
            let back = of(&r.items, "SYS-BRK-3");
            assert_eq!(back.change, ItemChange::Removed);
            assert_eq!(
                back.prose.as_ref().unwrap().describe(false),
                "turned back into text, wording unchanged"
            );
            assert!(back.text.is_none());
        }

        /// <tyr-item id="aa24b370-5e64-40ec-b2f5-816d9242e154" type="unittest">
        /// Over every example: each Markdown item turned back into text reads in `diff` as
        /// turned back, and made again (the version before) as made from the text, both
        /// with the wording unchanged.
        /// <tyr-link type="verifies" target="fa2845dc-4d95-4833-9a3e-eb3bdd3709ed"></tyr-link>
        /// </tyr-item>
        #[test]
        fn made_from_the_text_over_the_examples() {
            if !has_git() {
                eprintln!("git is not installed: skipped");
                return;
            }
            let tmp = tempfile::tempdir().unwrap();
            examples(tmp.path());
            let mut counted = 0;
            for e in std::fs::read_dir(tmp.path()).unwrap().flatten() {
                let p = e.path();
                let yaml = p.join("tyr-model.yaml");
                let model_text = std::fs::read_to_string(&yaml).unwrap();
                if !model_text.contains("\nvcs:") {
                    std::fs::write(&yaml, format!("{model_text}\nvcs: git\n")).unwrap();
                }
                git(&p, &["init", "-q"]);
                git(&p, &["add", "-A"]);
                git(&p, &["commit", "-qm", "First"]);
                let project = crate::scan::Project::load(&p).unwrap();
                let model = &project.model;
                // Every Markdown item that goes back into text, but one holding a list or
                // table of items (tyr's own lines, which the prose leaves out).
                let mut back = Vec::new();
                for it in &project.items {
                    let path = p.join(&it.file);
                    let markdown = it.file.ends_with(".md");
                    let list = it.data.contains("<tyr-list") || it.data.contains("<tyr-table");
                    if !markdown || list || it.id.is_empty() || it.data.trim().is_empty() {
                        continue;
                    }
                    if let Ok(Some(_)) = crate::edit::unwrap_item(model, &path, &it.id) {
                        back.push(it.id.clone());
                    }
                }
                let ws = Workspace::open(&p, Access::ReadOnly).unwrap();
                let r = diff(&ws, &DiffArgs::default()).unwrap();
                for id in &back {
                    let d = r.items.iter().find(|d| &d.item.id == id).unwrap();
                    let pr = d.prose.as_ref();
                    assert_eq!(
                        (d.change, pr.map(|p| (p.removed, p.added))),
                        (ItemChange::Removed, Some((0, 0))),
                        "{:?} {}",
                        p,
                        d.item.title
                    );
                }
                git(&p, &["add", "-A"]);
                git(&p, &["commit", "-qm", "Back"]);
                git(&p, &["checkout", "-q", "HEAD~1", "--", "."]);
                let ws = Workspace::open(&p, Access::ReadOnly).unwrap();
                let r = diff(&ws, &DiffArgs::default()).unwrap();
                for id in &back {
                    let d = r.items.iter().find(|d| &d.item.id == id).unwrap();
                    let pr = d.prose.as_ref();
                    assert_eq!(
                        (
                            d.change,
                            pr.map(|p| (p.removed, p.added, p.title.is_some()))
                        ),
                        (ItemChange::Added, Some((0, 0, false))),
                        "{:?} {}",
                        p,
                        d.item.title
                    );
                    counted += 1;
                }
            }
            assert!(counted > 20, "{counted}");
        }
    }
}
