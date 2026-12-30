//! What to do about an unresolved merge conflict whose sides hold items: git shares lines
//! that both sides have, such as a closing tag, so that "both joined" can make one item of
//! two or lose what one of them had.

use std::collections::HashMap;
use std::ops::Range;

use super::marker;
use super::tag::{self, Alone, Multiple};
use crate::formats::Format;
use crate::parse::ItemTag;
use crate::scan::{LineIndex, short_id};

/// How many items a message names.
const NAMED: usize = 6;

/// A conflict in its parts, each without its marker lines.
pub(super) struct Parts {
    pub(super) first: Range<usize>,
    /// The text both sides changed, after `|||||||` (git's diff3 and zdiff3 styles); it ends
    /// where the line `=======` begins.
    pub(super) base: Range<usize>,
    pub(super) second: Range<usize>,
    /// Whether there is a line `|||||||`, also with no text after it.
    pub(super) old: bool,
}

/// An item's opening tag on a side: its id, and where it starts and ends.
#[derive(Clone, PartialEq)]
struct Opened {
    id: Option<String>,
    at: usize,
    end: usize,
}

/// What a side holds.
#[derive(Default)]
struct Side {
    items: Vec<Opened>,
    /// The end of an item that begins above the conflict stands in it.
    ends_another: bool,
    /// Its last item has no closing tag in it.
    open: bool,
}

/// The parts of the conflict at `r`; `None` when they cannot be told, as with a heading
/// underlined by seven `=`.
pub(super) fn parts(text: &str, r: &Range<usize>) -> Option<Parts> {
    let (mut old, mut parted) = (None, None);
    let mut body = r.start;
    let mut at = r.start;
    for (n, line) in text[r.clone()].split_inclusive('\n').enumerate() {
        let next = at + line.len();
        let t = line.trim_end_matches(['\n', '\r']);
        let old_text = (t.strip_prefix("|||||||"))
            .is_some_and(|rest| rest.is_empty() || rest.starts_with(' '));
        // A second line of the same kind: which one parts the sides is not known.
        let again = match marker(t) {
            Some('=') => parted.replace((at, next)).is_some(),
            _ if old_text && parted.is_none() => old.replace((at, next)).is_some(),
            _ => false,
        };
        if again {
            return None;
        }
        if n == 0 {
            body = next;
        }
        at = next;
    }
    let (middle, after) = parted?;
    let end = r.start + text[r.clone()].rfind('\n').map_or(0, |i| i + 1);
    let (first, base) = match old {
        Some((from, to)) => (body..from, to..middle),
        None => (body..middle, middle..middle),
    };
    Some(Parts {
        first,
        base,
        second: after..end.max(after),
        old: old.is_some(),
    })
}

/// Those of `tags`, which are in order, that start in `r`.
fn within<'a>(tags: &'a [ItemTag], r: &Range<usize>) -> &'a [ItemTag] {
    let before = |at: usize| {
        tags.partition_point(|t| {
            #[cfg(test)]
            crate::growth::step();
            t.span.start < at
        })
    };
    let (from, to) = (before(r.start), before(r.end));
    &tags[from..to.max(from)]
}

fn side(tags: &[ItemTag], r: &Range<usize>) -> Side {
    let mut out = Side::default();
    for t in within(tags, r) {
        match t.closing {
            true if out.items.is_empty() => out.ends_another = true,
            true => out.open = false,
            false => {
                out.items.push(Opened {
                    id: t.id.clone(),
                    at: t.span.start,
                    end: t.span.end,
                });
                out.open = !t.self_closing;
            }
        }
    }
    out
}

/// `text` with one side alone in each of the conflicts `all`, the `first` or the second; the
/// rest of them blank, so that every offset stays.
pub(super) fn alone(text: &str, all: &[Range<usize>], first: bool) -> String {
    let split: Vec<Option<Parts>> = all.iter().map(|r| parts(text, r)).collect();
    one_side(text, all, &split, first)
}

fn one_side(text: &str, all: &[Range<usize>], split: &[Option<Parts>], first: bool) -> String {
    let mut one = String::with_capacity(text.len());
    for (r, p) in all.iter().zip(split) {
        let kept = p.as_ref().map(|p| match first {
            true => p.first.clone(),
            false => p.second.clone(),
        });
        let kept = kept.unwrap_or(r.end..r.end);
        one.push_str(&text[one.len()..r.start]);
        blank(&mut one, &text[r.start..kept.start]);
        one.push_str(&text[kept.clone()]);
        blank(&mut one, &text[kept.end..r.end]);
    }
    one.push_str(&text[one.len()..]);
    one
}

/// The tags of items in `text`, those of each side read with that side alone in every
/// conflict: with both in it, a code fence or a comment that a side opens hides what
/// follows. Tags in the old text, and in a conflict whose parts are unclear, are left out.
fn tags_of(
    text: &str,
    format: &dyn Format,
    all: &[Range<usize>],
    split: &[Option<Parts>],
) -> (Vec<ItemTag>, [Alone; 2]) {
    let mut out = Vec::new();
    let alone = [true, false].map(|first| {
        let one = one_side(text, all, split, first);
        let of_second = |at: usize| {
            holding(all, at)
                .and_then(|k| split[k].as_ref())
                .is_some_and(|p| p.second.contains(&at))
        };
        let scan = format.views(&one).scan;
        out.extend(
            (crate::parse::item_tags(&scan).into_iter())
                .filter(|t| first != of_second(t.span.start)),
        );
        Alone::new(scan)
    });
    out.sort_by_key(|t| t.span.start);
    (out, alone)
}

/// Which of the conflicts `all`, in order, holds the offset `at`.
fn holding(all: &[Range<usize>], at: usize) -> Option<usize> {
    let k = all
        .partition_point(|r| {
            #[cfg(test)]
            crate::growth::step();
            r.start <= at
        })
        .checked_sub(1)?;
    all[k].contains(&at).then_some(k)
}

/// Whether `line` opens or closes a code fence.
fn is_fence(line: &str) -> bool {
    line.starts_with("```") || line.starts_with("~~~")
}

/// Whether `line` opens a code fence that names what is in it, as those around tags do.
fn opens_fence(line: &str) -> bool {
    is_fence(line) && !line.trim_end().trim_start_matches(['`', '~']).is_empty()
}

/// Add as many bytes as `text` has to `out`, blank, with its line ends.
fn blank(out: &mut String, text: &str) {
    out.extend(text.bytes().map(|b| match b {
        b'\r' | b'\n' => char::from(b),
        _ => ' ',
    }));
}

/// `a`, `a and b`, `a, b and c`.
pub(super) fn listed(all: &[String]) -> String {
    match all {
        [] => String::new(),
        [one] => one.clone(),
        [most @ .., last] => format!("{} and {last}", most.join(", ")),
    }
}

/// Names for `all`, each made by `name`, the first [`NAMED`] of them.
fn named(all: &[Opened], name: impl Fn(&Opened) -> String) -> String {
    let mut names: Vec<String> = all.iter().take(NAMED).map(name).collect();
    if all.len() > NAMED {
        names.push(format!("{} more", all.len() - NAMED));
    }
    listed(&names)
}

/// For each of the conflicts `all` of `text`, in order, what to do about it; `None` where
/// the general words fit: it stands in no item and no side, or one alone, holds one, or its
/// parts are unclear. `multiple` tells the fields that take several values.
pub(super) fn advice(
    text: &str,
    format: &dyn Format,
    all: &[Range<usize>],
    multiple: Multiple,
) -> Vec<Option<String>> {
    let mut out = vec![None; all.len()];
    let split: Vec<Option<Parts>> = all.iter().map(|r| parts(text, r)).collect();
    let (tags, alone) = tags_of(text, format, all, &split);
    let source = format.comments().is_some();
    let index = LineIndex::new(text);
    let line = |at: usize| index.line(at);
    let inside = |at: usize| holding(all, at);
    // Where each item begins, by its id, and the tags outside conflicts.
    let mut places: HashMap<&str, Vec<usize>> = HashMap::new();
    for t in tags.iter().filter(|t| !t.closing) {
        if let Some(id) = &t.id {
            places.entry(id).or_default().push(t.span.start);
        }
    }
    let outside: Vec<&ItemTag> = (tags.iter())
        .filter(|t| inside(t.span.start).is_none())
        .collect();
    // Conflicts within the lines that two items of an earlier one share, with its answer.
    let mut shares: Vec<(usize, String)> = Vec::new();
    // What to say of a conflict that is none of these.
    let mut else_say: Vec<(usize, String)> = Vec::new();
    for (k, p) in split.iter().enumerate() {
        let Some(p) = p else { continue };
        let (a, b) = (side(&tags, &p.first), side(&tags, &p.second));
        let delete = match text[p.base.clone()].trim().is_empty() {
            true => "delete the marker lines",
            false => "delete the marker lines, with the old text between `|||||||` and `=======`",
        };
        // The closing tag that a side goes on to below the conflict, when one is next.
        let next = outside.partition_point(|t| t.span.start < all[k].end);
        let below = outside.get(next).copied().filter(|t| t.closing);
        let shared = below.filter(|_| !(a.ends_another && b.ends_another));
        let shared = shared.map(|t| t.span.start);
        let held: Vec<Opened> = a.items.iter().chain(&b.items).cloned().collect();
        let items = |of: Option<&str>| {
            if held.is_empty() {
                return None;
            }
            let of = of.map(crate::scan::canonical_id);
            let clash = |id: &str| {
                (held
                    .iter()
                    .filter_map(|o| o.id.as_deref())
                    .chain(of.as_deref()))
                .any(|other| other != id && short_id(other) == short_id(id))
            };
            let ending = [(&a, &p.first), (&b, &p.second)];
            let closing = (ending.into_iter().filter(|(s, _)| s.ends_another))
                .find_map(|(_, r)| within(&tags, r).first());
            let whole = named(&held, |o| match &o.id {
                Some(id) if clash(id) => format!("{id} (line {})", line(o.at)),
                Some(id) => format!("{} (line {})", short_id(id), line(o.at)),
                None => format!("the one at line {}", line(o.at)),
            });
            let end = match closing {
                Some(t) => format!(", above its `</tyr-item>` at line {},", line(t.span.start)),
                None => String::new(),
            };
            Some(format!(
                "; below the tag keep in that item{end} what each side changed of it, and what both \
                 have once; after its end keep {whole}, whole, to a closing `</tyr-item>` of its own"
            ))
        };
        let in_tag = tag::in_tag(
            &alone,
            &all[k],
            p,
            (delete, multiple),
            &line,
            shared,
            &items,
        );
        if let Some(says) = in_tag {
            else_say.push((k, says));
            continue;
        }
        if a.items.is_empty() && b.items.is_empty() {
            let mut once = tag::once(&alone, p, multiple);
            if let Some(at) = tag::ended_below(&alone, p, all[k].end) {
                // (The conflict ends in its last marker line, whose line end is not of it.)
                let (from, to) = (line(all[k].end) + 1, line(at));
                let lines = match from == to {
                    true => format!("line {to}, which ends"),
                    false => format!("lines {from} to {to}, which end"),
                };
                once += &format!(
                    ", with {lines} the last tag of both sides, also at the end of the first side \
                     (above line {})",
                    line(p.first.end)
                );
            }
            // The item it stands in, when no other conflict makes that unclear.
            let before = tags.partition_point(|t| t.span.start < all[k].start);
            let around = (before.checked_sub(1).map(|i| &tags[i]))
                .filter(|t| !t.closing && !t.self_closing && inside(t.span.start).is_none());
            let Some(t) = around else {
                if !once.is_empty() {
                    let says = format!("keep one side, or both joined{once}, and {delete}");
                    else_say.push((k, says));
                }
                continue;
            };
            let of = match &t.id {
                Some(id) => format!("{} (line {})", short_id(id), line(t.span.start)),
                None => format!("the item at line {}", line(t.span.start)),
            };
            let other = "lines written for another item, which a branch moved or replaced, go \
                         to that one";
            out[k] = Some(match a.ends_another && b.ends_another {
                true => format!(
                    "both sides hold the end of {of}: keep its `</tyr-item>` once, with what \
                     each side has above it above{once}, and what each has below it below, and \
                     {delete}; {other}"
                ),
                false => format!(
                    "keep one side, or both joined{once}, and {delete}. Both sides are read as of \
                     {of}: {other}"
                ),
            });
            continue;
        }
        let here: Vec<Opened> = a.items.iter().chain(&b.items).cloned().collect();
        let short = |id: &str| {
            let s = short_id(id);
            let clash = (here.iter().filter_map(|o| o.id.as_deref()))
                .any(|other| other != id && short_id(other) == s);
            (if clash { id } else { s }).to_string()
        };
        let name = |o: &Opened| match &o.id {
            Some(id) => short(id),
            None => "one without an id".to_string(),
        };
        let with_line = |o: &Opened| format!("{} (line {})", name(o), line(o.at));

        // Items that stand in this file outside the conflict, or in another one's side.
        let elsewhere = |o: &Opened, in_conflict: bool| {
            let id = o.id.as_ref()?;
            (places.get(id.as_str())?.iter().copied()).find(|&at| match inside(at) {
                None => !in_conflict,
                Some(j) if j == k => false,
                Some(_) => in_conflict,
            })
        };
        let part = a.ends_another || b.ends_another;
        let mut once: Vec<Opened> = Vec::new();
        for o in &here {
            if o.id.is_none() || !once.iter().any(|x| x.id == o.id) {
                once.push(o.clone());
            }
        }
        let (moved, rest): (Vec<Opened>, Vec<Opened>) =
            (once.into_iter()).partition(|o| elsewhere(o, false).is_some());
        let (twice, rest): (Vec<Opened>, Vec<Opened>) =
            (rest.into_iter()).partition(|o| elsewhere(o, true).is_some());
        if !(moved.is_empty() && twice.is_empty()) {
            let mut said = Vec::new();
            // The lines below that go with it, when the other side begins no item they end.
            let tail = |s: &Side, other: &Side| {
                (s.items.last()).is_some_and(|o| s.open && !other.open && moved.contains(o))
            };
            let tail = below
                .filter(|_| tail(&a, &b) || tail(&b, &a))
                .map(|t| {
                    format!(
                        ", the last one with its lines below the conflict, to line {}",
                        line(t.span.start)
                    )
                })
                .unwrap_or_default();
            if let [first, more @ ..] = moved.as_slice() {
                let at = |o: &Opened| line(elsewhere(o, false).unwrap_or(o.at));
                let (it, one) = match more {
                    [] => ("it", "it"),
                    _ => ("them", "each"),
                };
                let stand = named(&moved, |o| match o == first {
                    true => format!("{} also stands at line {}", name(o), at(o)),
                    false => format!("{} at line {}", name(o), at(o)),
                });
                said.push(format!(
                    "{stand}, where one branch moved {it}: leave {it} out here{}, after \
                     carrying over what differs in {one}",
                    match more {
                        [] => tail.replace(", the last one with", ", with"),
                        _ => tail,
                    }
                ));
            }
            for o in twice.iter().take(NAMED) {
                let at = elsewhere(o, true).unwrap_or(o.at);
                let start = inside(at).map_or(at, |j| all[j].start);
                said.push(format!(
                    "{} also stands in the conflict at line {} (line {}): keep it in one of the \
                     two places only, with what each branch changed",
                    name(o),
                    line(start),
                    line(at)
                ));
            }
            if !rest.is_empty() {
                said.push(format!(
                    "keep {}, whole, to a closing `</tyr-item>` of its own",
                    named(&rest, with_line)
                ));
            }
            if part {
                said.push(
                    "of the item above, whose end is in the conflict, keep what each side changed"
                        .to_string(),
                );
            }
            out[k] = Some(format!("{}; then {delete}", said.join("; ")));
            continue;
        }
        if a.items.is_empty() || b.items.is_empty() {
            // One side ends an item and begins another: what the other side holds is of the
            // first, and joined it would become part of the second.
            let (has, other, of) = match b.items.is_empty() {
                true => (&a, &p.second, "second"),
                false => (&b, &p.first, "first"),
            };
            if has.ends_another && !text[other.clone()].trim().is_empty() {
                let (one, it) = match has.items.len() {
                    1 => ("begins", "it"),
                    _ => ("begin", "them"),
                };
                let begun = if of == "second" { &p.first } else { &p.second };
                let closing = (within(&tags, begun).first()).map_or(begun.start, |t| t.span.start);
                let ends = line(closing);
                // Its tags may stand in a code fence of their own, which is no place for text.
                let fence = (text[begun.start..closing].lines().rev())
                    .find(|l| is_fence(l))
                    .is_some_and(opens_fence);
                let fence = match !source && fence {
                    true => " (text above the code fence around it)",
                    false => "",
                };
                out[k] = Some(format!(
                    "{} {one} on one side only, and the {of} side is of the item above {it}: \
                     put its lines into that item, above its `</tyr-item>` at line {ends}{fence}, \
                     keeping what each side changed, and {delete}. Lines written for another item, \
                     which a branch moved or replaced, go to that one",
                    named(&has.items, with_line)
                ));
            }
            continue;
        }

        let shared = |o: &Opened| {
            o.id.is_some()
                && [&a, &b]
                    .iter()
                    .all(|s| s.items.iter().any(|x| x.id == o.id))
        };
        let above = match part {
            true => " and the end of the item above",
            false => "",
        };
        if rest.iter().all(shared) {
            // Nothing but the tag on each side.
            let bare = [(&a, &p.first), (&b, &p.second)].iter().all(|(s, r)| {
                matches!(s.items.as_slice(), [o] if text[r.start..o.at].trim().is_empty()
                    && text[o.end..r.end].trim().is_empty())
            });
            out[k] = Some(match rest.as_slice() {
                [one] if bare => format!(
                    "both sides hold the tag of {}: keep one tag, with the values of both{}, and \
                     {delete}",
                    name(one),
                    tag::both_tags(&alone, a.items[0].at, b.items[0].at, multiple)
                ),
                all => format!(
                    "both sides hold {}{above}: keep {} once, with the values, links and text that \
                     each side changed, and {delete}",
                    named(all, name),
                    if all.len() == 1 && !part {
                        "it"
                    } else {
                        "each"
                    }
                ),
            });
            continue;
        }
        let what = match rest.len() {
            2 => "two items".to_string(),
            n => format!("{n} items"),
        };
        let what = format!("its sides are {what}, {}{above}", named(&rest, with_line));
        let whole = format!(
            "{what}: keep each of them once, whole and with what each side changed, to a \
             closing `</tyr-item>` of its own, and {delete}"
        );
        if part || rest.iter().any(shared) || a.open != b.open {
            out[k] = Some(whole);
            continue;
        }
        let keep = if rest.len() == 2 { "both" } else { "all" };
        // The line that ends the first side: `|||||||`, else `=======`.
        let middle = line(p.first.end);
        if !a.open {
            // The first side closes the code fence that the line above the conflict opens,
            // and the second begins in it.
            let ends = (within(&tags, &p.first).iter()).rfind(|t| t.closing);
            let above = text[..all[k].start].lines().next_back().unwrap_or("");
            let fence = !source
                && opens_fence(above)
                && text[p.second.start..b.items[0].at].trim().is_empty()
                && ends.is_some_and(|t| {
                    let after = &text[t.span.end..p.first.end];
                    after
                        .lines()
                        .find(|l| !l.trim().is_empty())
                        .is_some_and(is_fence)
                });
            out[k] = Some(match (fence, source) {
                (true, _) => format!(
                    "{what}: keep {keep}, one after the other. The code fence above them, line \
                     {}, opens for both: copy that line to the end of the first side, above line \
                     {middle}, then {delete}",
                    line(all[k].start) - 1
                ),
                (false, true) => format!(
                    "{what}: keep {keep}, one after the other, and {delete}; code that both \
                     need, such as a closing brace, may stand only once"
                ),
                (false, false) => {
                    format!("{what}: keep {keep}, one after the other, and {delete}")
                }
            });
            continue;
        }

        // Both sides go on below the conflict, to one closing tag.
        let end = all[k].end;
        let Some(closing) = below else {
            out[k] = Some(whole);
            continue;
        };
        let between: Vec<usize> = (k + 1..all.len())
            .take_while(|&j| all[j].start < closing.span.start)
            .collect();
        let from = line(end) + 1;
        let mut to = line(closing.span.start);
        // The first side begins above its item's code fence, so it ends below one.
        let before = &text[p.first.start..a.items[0].at];
        if !source
            && before.lines().any(opens_fence)
            && text[closing.span.end..]
                .lines()
                .nth(1)
                .is_some_and(is_fence)
        {
            to += 1;
        }
        if let Some(&j) = between.first() {
            out[k] = Some(format!(
                "{what}, and the lines from {from} to {to}, with another conflict at line {}, \
                 belong to both: write each item whole, one after the other, and {delete}",
                line(all[j].start)
            ));
            let (Some(first), Some(second)) = (a.items.last(), b.items.last()) else {
                continue;
            };
            let says = format!(
                "it goes on with the conflict at line {}, whose sides are two items: its first \
                 side belongs to {}, the second to {}. Resolve them together",
                line(all[k].start),
                name(first),
                name(second)
            );
            shares.extend(between.into_iter().map(|j| (j, says.clone())));
            continue;
        }
        let code = match source {
            true => ", with the code the first item is about",
            false => "",
        };
        out[k] = Some(match from == to {
            true => format!(
                "{what}: keep {keep}. Each needs its own closing `</tyr-item>`, and only one \
                 stands below: copy line {to} to the end of the first side, above line \
                 {middle}{code}, then {delete}"
            ),
            false => format!(
                "{what}: keep {keep}. The lines after the conflict to the closing \
                 `</tyr-item>`, {from} to {to}, belong to both: copy them to the end of the \
                 first side, above line {middle}{code}, then {delete}"
            ),
        });
    }
    for (j, says) in shares.into_iter().chain(else_say) {
        out[j].get_or_insert(says);
    }
    out
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="d17b5e93-0f4a-4c82-a6d9-2e8c3b71f506" type="unittest">
    /// What the message on a conflict says by what its sides hold: no item, in one or outside,
    /// or one side alone; two or more different ones that share the lines below, that are whole, whose
    /// shared lines hold another conflict, in a source file, or without ids; the same one in
    /// both, by its tag or whole; one that also stands outside the conflict or in another
    /// one; a tag that begins above the conflict, by what its attributes are on each side; a field or a
    /// link that both sides hold; and the general words where the sides cannot be told apart. An example of a tag
    /// in a code fence and the old text of diff3 count for nothing.
    /// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_conflict_says_what_to_do_by_its_sides() {
        let a = "aaaaaaaa-0000-4000-8000-000000000001";
        let b = "bbbbbbbb-0000-4000-8000-000000000002";
        let c = "cccccccc-0000-4000-8000-000000000003";
        let open = |id: &str| format!("<tyr-item id=\"{id}\" type=\"req\">\nText.\n");
        let whole = |id: &str| format!("{}</tyr-item>\n", open(id));
        let conflict = |x: &str, y: &str| format!("<<<<<<< HEAD\n{x}=======\n{y}>>>>>>> side\n");
        let old = |x: &str, o: &str, y: &str| {
            format!("<<<<<<< HEAD\n{x}||||||| 1a2b3c4\n{o}=======\n{y}>>>>>>> side\n")
        };
        let general = "keep one side, or both joined, and delete the marker lines";
        let in_an_item =
            "keep one side, or both joined, and delete the marker lines. Both sides are read as of";
        let cut_tag = |id: &str| format!("<tyr-item id=\"{id}\" type=\"req\"\n");
        let two = "its sides are two items, aaaaaaaa (line 2) and bbbbbbbb";
        let cases: Vec<(&str, String, Vec<String>)> = vec![
            (
                "a.md",
                conflict("Ours.\n", "Theirs.\n"),
                vec![general.into()],
            ),
            ("a.md", conflict(&whole(a), ""), vec![general.into()]),
            (
                "a.md",
                conflict(&format!("```\n{}```\n", whole(a)), &whole(b)),
                vec![general.into()],
            ),
            // A heading underlined with seven `=` parts the sides where nobody knows.
            (
                "a.md",
                conflict(&format!("Title\n=======\n{}", whole(a)), &whole(b)),
                vec![general.into()],
            ),
            (
                "a.md",
                conflict(&whole(a), &whole(b)),
                vec![format!(
                    "{two} (line 6): keep both, one after the other, and delete the marker lines"
                )],
            ),
            (
                "a.md",
                conflict(&open(a), &open(b)) + "</tyr-item>\n",
                vec![format!(
                    "{two} (line 5): keep both. Each needs its own closing `</tyr-item>`, and \
                     only one stands below: copy line 8 to the end of the first side, above \
                     line 4, then delete the marker lines"
                )],
            ),
            (
                "a.md",
                old(&open(a), "Old.\n", &open(b)) + "\nBoth.\n</tyr-item>\n",
                vec![format!(
                    "{two} (line 7): keep both. The lines after the conflict to the closing \
                     `</tyr-item>`, 10 to 12, belong to both: copy them to the end of the first \
                     side, above line 4, then delete the marker lines, with the old text \
                     between `|||||||` and `=======`"
                )],
            ),
            // The code fence that a side opens is closed below the conflict.
            (
                "a.md",
                conflict(
                    &format!("## A\n\n```xml tyr\n{}", open(a)),
                    &format!("## B\n\n```xml tyr\n{}", open(b)),
                ) + "</tyr-item>\n```\n",
                vec![
                    "its sides are two items, aaaaaaaa (line 5) and bbbbbbbb (line 11): keep \
                     both. The lines after the conflict to the closing `</tyr-item>`, 14 to 15, \
                     belong to both: copy them to the end of the first side, above line 7, then \
                     delete the marker lines"
                        .into(),
                ],
            ),
            (
                "a.md",
                conflict(&(whole(a) + &open(c)), &open(b)) + "</tyr-item>\n",
                vec![
                    "its sides are 3 items, aaaaaaaa (line 2), cccccccc (line 5) and bbbbbbbb \
                     (line 8): keep all. Each needs"
                        .into(),
                ],
            ),
            (
                "a.md",
                conflict(&open(a), &open(b))
                    + "Both.\n"
                    + &conflict("x\n", "y\n")
                    + "</tyr-item>\n",
                vec![
                    format!(
                        "{two} (line 5), and the lines from 8 to 14, with another conflict at \
                         line 9, belong to both: write each item whole, one after the other, \
                         and delete the marker lines"
                    ),
                    "it goes on with the conflict at line 1, whose sides are two items: its \
                     first side belongs to aaaaaaaa, the second to bbbbbbbb. Resolve them \
                     together"
                        .into(),
                ],
            ),
            // One side ends an item and begins another; the other is of the first.
            (
                "a.md",
                open(a)
                    + &conflict(&format!("Ours.\n</tyr-item>\n{}", open(b)), "Theirs.\n")
                    + "</tyr-item>\n",
                vec![
                    "bbbbbbbb (line 6) begins on one side only, and the second side is of the \
                     item above it: put its lines into that item, above its `</tyr-item>` at \
                     line 5, keeping what each side changed, and delete the marker lines. Lines \
                     written for another item, which a branch moved or replaced, go to that one"
                        .into(),
                ],
            ),
            (
                "a.md",
                open(a)
                    + &conflict(
                        &format!("Ours.\n\n```xml tyr\n</tyr-item>\n```\n\n{}", open(b)),
                        "Theirs.\n",
                    )
                    + "</tyr-item>\n",
                vec![
                    "bbbbbbbb (line 10) begins on one side only, and the second side is of the \
                     item above it: put its lines into that item, above its `</tyr-item>` at \
                     line 7 (text above the code fence around it), keeping"
                        .into(),
                ],
            ),
            // In an item: whose lines they are is for the reader to say.
            (
                "a.md",
                open(a) + &conflict("Ours.\n", "Theirs.\n") + "</tyr-item>\n",
                vec![
                    "keep one side, or both joined, and delete the marker lines. Both sides are \
                     read as of aaaaaaaa (line 1): lines written for another item, which a branch \
                     moved or replaced, go to that one"
                        .into(),
                ],
            ),
            (
                "a.md",
                open(a)
                    + &conflict(
                        "Ours.\n</tyr-item>\n\nProse.\n",
                        "Theirs.\n</tyr-item>\n\nMore.\n",
                    ),
                vec![
                    "both sides hold the end of aaaaaaaa (line 1): keep its `</tyr-item>` once, \
                     with what each side has above it above, and what each has below it below, \
                     and delete the marker lines; lines written for another item"
                        .into(),
                ],
            ),
            (
                "a.md",
                whole(a) + &conflict("Ours.\n", "Theirs.\n") + &whole(b),
                vec![general.into()],
            ),
            // Fences that both sides open and that close once below hide no later conflict.
            (
                "a.md",
                conflict(
                    &format!("```xml tyr\n{}```\n\nA.\n\n```xml tyr\n", open(a)),
                    &format!("```xml tyr\n{}```\n\nB.\n\n```xml tyr\n", open(b)),
                ) + "<tyr-link type=\"t\" target=\"x\"/>\n"
                    + &conflict(
                        "<tyr-field name=\"key\">R-1</tyr-field>\n",
                        "<tyr-field name=\"key\">R-2</tyr-field>\n",
                    )
                    + "</tyr-item>\n```\n",
                vec![
                    "its sides are two items, aaaaaaaa (line 3) and bbbbbbbb (line 12), and the \
                     lines from 20 to 27, with another conflict at line 21, belong to both"
                        .into(),
                    "it goes on with the conflict at line 1".into(),
                ],
            ),
            (
                "a.md",
                open(a)
                    + &conflict(
                        &format!("Ours.\n</tyr-item>\n{}", open(b)),
                        &format!("Theirs.\n</tyr-item>\n{}More.\n", open(b)),
                    )
                    + "</tyr-item>\n",
                vec![
                    "both sides hold bbbbbbbb and the end of the item above: keep each once, \
                     with the values, links and text that each side changed, and delete"
                        .into(),
                ],
            ),
            // Moved, with its end below the conflict.
            (
                "a.md",
                whole(a) + &conflict(&open(a), "") + "More.\n</tyr-item>\n",
                vec![
                    "aaaaaaaa also stands at line 1, where one branch moved it: leave it out \
                     here, with its lines below the conflict, to line 10, after carrying over \
                     what differs in it; then delete the marker lines"
                        .into(),
                ],
            ),
            // No closing tag to share.
            (
                "a.md",
                conflict(&open(a), &open(b)) + &whole(c),
                vec![format!(
                    "{two} (line 5): keep each of them once, whole and with what each side \
                     changed, to a closing `</tyr-item>` of its own, and delete the marker lines"
                )],
            ),
            (
                "a.md",
                conflict(
                    "<tyr-item type=\"req\" key=\"R-1\">\n</tyr-item>\n",
                    "<tyr-item type=\"req\" key=\"R-2\">\n</tyr-item>\n",
                ),
                vec![
                    "its sides are two items, one without an id (line 2) and one without an id \
                     (line 5): keep both, one after"
                        .into(),
                ],
            ),
            (
                "a.rs",
                conflict(
                    &format!("// <tyr-item id=\"{a}\" type=\"req\">\n// A.\n"),
                    &format!("// <tyr-item id=\"{b}\" type=\"req\">\n// B.\n"),
                ) + "// </tyr-item>\nfn both() {}\n",
                vec![format!(
                    "{two} (line 5): keep both. Each needs its own closing `</tyr-item>`, and \
                     only one stands below: copy line 8 to the end of the first side, above \
                     line 4, with the code the first item is about, then delete"
                )],
            ),
            // The same item.
            (
                "a.md",
                conflict(
                    &format!("<tyr-item id=\"{a}\" type=\"req\" key=\"R-1\">\n"),
                    &format!("<tyr-item id=\"{a}\" type=\"req\" key=\"R-2\">\n"),
                ) + "Text.\n</tyr-item>\n",
                vec![
                    "both sides hold the tag of aaaaaaaa: keep one tag, with the values of \
                     both (`key` is on both sides: keep one value), and delete the marker lines"
                        .into(),
                ],
            ),
            (
                "a.md",
                old(&open(a), &open(a), &format!("{}More.\n", open(a))) + "</tyr-item>\n",
                vec![
                    "both sides hold aaaaaaaa: keep it once, with the values, links and text \
                     that each side changed, and delete the marker lines, with the old text"
                        .into(),
                ],
            ),
            (
                "a.md",
                conflict(&(whole(a) + &whole(b)), &whole(a)),
                vec![
                    "its sides are two items, aaaaaaaa (line 2) and bbbbbbbb (line 5): keep \
                     each of them once, whole"
                        .into(),
                ],
            ),
            // Moved by one branch.
            (
                "a.md",
                conflict(&(whole(a) + &whole(b)), "") + &whole(a),
                vec![
                    "aaaaaaaa also stands at line 10, where one branch moved it: leave it out \
                     here, after carrying over what differs in it; keep bbbbbbbb (line 5), \
                     whole, to a closing `</tyr-item>` of its own; then delete the marker lines"
                        .into(),
                ],
            ),
            (
                "a.md",
                conflict(&whole(a), "") + "\n" + &conflict("", &whole(a)),
                vec![
                    "aaaaaaaa also stands in the conflict at line 8 (line 10): keep it in one \
                     of the two places only, with what each branch changed; then delete"
                        .into(),
                    "aaaaaaaa also stands in the conflict at line 1 (line 2): keep it in one"
                        .into(),
                ],
            ),
            // Inside a tag: its end, a value on both sides, a field that takes several, and
            // text below it; a tag that ends below the conflict, one without an id, a link.
            (
                "a.md",
                cut_tag(a)
                    + &conflict("  since=\"1.1\">\n", "  owner=\"Ann\">\n")
                    + "Text.\n</tyr-item>\n",
                vec![
                    "both sides are inside the tag of aaaaaaaa (line 1): keep the attributes of \
                     both, each once, with one `>` after the last; then delete the marker lines"
                        .into(),
                ],
            ),
            (
                "a.md",
                cut_tag(a)
                    + &old(
                        "  owner=\"Bo\" tags=\"a, b\">\nOurs.\n",
                        "  owner=\"Al\" tags=\"a\">\n",
                        "  owner=\"Ann\"\n  tags=\"a, c\">\n",
                    )
                    + "</tyr-item>\n",
                vec![
                    "both sides are inside the tag of aaaaaaaa (line 1): keep the attributes of \
                     both, each once (`owner` is on both sides: keep one value; `tags` is on \
                     both sides: keep the values of both in it, each once, with commas between), with one \
                     `>` after the last; below the tag keep what each side changed there, and what \
                     both have once; then \
                     delete the marker lines, with the old text"
                        .into(),
                ],
            ),
            (
                "a.md",
                "<tyr-item type=\"req\"\n".to_string()
                    + &conflict("  since=\"1.1\"\n", "  since=\"1.2\"\n")
                    + "  owner=\"Ann\"/>\n",
                vec![
                    "both sides are inside the tag of the item at line 1: keep the attributes \
                     of both, each once (`since` is on both sides: keep one value); then delete"
                        .into(),
                ],
            ),
            (
                "a.rs",
                format!("// <tyr-item id=\"{a}\"\n")
                    + &conflict("//   since=\"1.1\"/>\n", "//   owner=\"Ann\"/>\n"),
                vec![
                    "both sides are inside the tag of aaaaaaaa (line 1): keep the attributes of \
                     both, each once, with one `/>` after the last; then delete"
                        .into(),
                ],
            ),
            (
                "a.md",
                open(a)
                    + "<tyr-link type=\"refines\"\n"
                    + &conflict(
                        &format!("  target=\"{b}\"/>\n"),
                        &format!("  target=\"{c}\"/>\n"),
                    )
                    + "</tyr-item>\n",
                vec![
                    "both sides are in the `<tyr-link>` tag at line 3, with another `target` \
                     each: write two whole tags, or keep one side, and delete the marker lines"
                        .into(),
                ],
            ),
            // Two items whose tags share their beginning.
            (
                "a.md",
                "<tyr-item\n".to_string()
                    + &conflict(
                        &format!("  id=\"{a}\" type=\"req\">\nA.\n"),
                        &format!("  id=\"{b}\" type=\"req\">\nB.\n"),
                    )
                    + "</tyr-item>\n",
                vec![
                    "its sides are two items, aaaaaaaa and bbbbbbbb, whose tags begin together \
                     at line 1: write each of them whole, one after the other, each to a closing \
                     `</tyr-item>` of its own; the lines above the conflict from the heading or \
                     the code fence that belongs to the tag, and those below it to line 9, \
                     belong to both; then delete"
                        .into(),
                ],
            ),
            // The tag ends above: text, and a `>` of it.
            (
                "a.md",
                open(a) + "a > b\n" + &conflict("x > y\n", "since=\"1\">\n") + "</tyr-item>\n",
                vec![format!("{} aaaaaaaa", in_an_item)],
            ),
            // The same field or link on both sides.
            (
                "a.md",
                open(a)
                    + &conflict(
                        &format!(
                            "<tyr-field name=\"owner\">Bo</tyr-field>\n<tyr-field name=\"tags\">a\
                             </tyr-field>\n<tyr-link type=\"refines\" target=\"{b}\"/>\n"
                        ),
                        &format!(
                            "<tyr-field name=\"owner\">Ann</tyr-field>\n<tyr-field name=\"tags\">b\
                             </tyr-field>\n<tyr-link type=\"refines\" target=\"{b}\" reviewed=\"1\"/>\n"
                        ),
                    )
                    + "</tyr-item>\n",
                vec![
                    "keep one side, or both joined, with the field `owner`, the field `tags`, \
                     with the values of both in it, and the 'refines' link to bbbbbbbb only \
                     once, and delete the marker lines. Both sides are read as of aaaaaaaa"
                        .into(),
                ],
            ),
            (
                "a.md",
                open(a)
                    + &conflict(
                        &format!("<tyr-link type=\"refines\" target=\"{b}\"/>\n"),
                        &format!("<tyr-link type=\"refines\" target=\"{c}\"/>\n"),
                    )
                    + "</tyr-item>\n",
                vec![format!("{} aaaaaaaa", in_an_item)],
            ),
            // One in the old text alone stands nowhere.
            (
                "a.md",
                old("", &whole(a), "New.\n") + &old(&whole(a), "", ""),
                vec![general.into(), general.into()],
            ),
        ];
        let d = tempfile::tempdir().unwrap();
        std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: req\n    files: [markdown, rust]\n",
        )
        .unwrap();
        let model = crate::model::Model::load(&d.path().join("tyr-model.yaml")).unwrap();
        for (name, text, says) in cases {
            let format = &model.file_type_for(&d.path().join(name)).unwrap().format;
            let crlf = text.replace('\n', "\r\n");
            for text in [&text, &crlf] {
                let all = super::super::conflicts(text, None, &**format);
                let found = super::super::remedies(text, &**format, &all, &|n| n == "tags");
                assert_eq!(found.len(), says.len(), "{text}");
                for (found, says) in found.iter().zip(&says) {
                    assert!(found.starts_with(says.as_str()), "{says}\n{found}\n{text}");
                }
            }
        }
    }

    /// <tyr-item id="2be7c0d4-93f1-4a68-b5e2-71d8f6a40c39" type="unittest">
    /// The work to say what to do about the conflicts of a file grows with the file, not
    /// with its square: sixteen times as many, each with two items that share an end, take
    /// less than 64 times the steps and allocations.
    /// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_conflicts_take_linear_time() {
        use crate::growth::{LIMIT, growth};
        let d = tempfile::tempdir().unwrap();
        let path = d.path().join("tyr-model.yaml");
        std::fs::write(&path, "items:\n  - name: req\n    files: [markdown]\n").unwrap();
        let model = crate::model::Model::load(&path).unwrap();
        let format = &model.file_type_for(&d.path().join("a.md")).unwrap().format;
        let open = |n: usize| {
            format!("<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"req\">\nText.\n")
        };
        let text = |n: usize| -> String {
            (0..n)
                .map(|i| {
                    let (a, b) = (open(2 * i), open(2 * i + 1));
                    format!("<<<<<<< a\n{a}=======\n{b}>>>>>>> b\n</tyr-item>\n\n")
                })
                .collect()
        };
        let run = |t: &str| {
            let all = super::super::conflicts(t, None, &**format);
            let found = super::super::remedies(t, &**format, &all, &|_| false);
            assert!(
                found
                    .iter()
                    .all(|f| f.contains("keep both. Each needs its own"))
            );
        };
        let (small, large) = (text(100), text(1600));
        let g = growth(100, || run(&small), || run(&large));
        assert!(g.ratio() < LIMIT, "{g}");
    }
}
