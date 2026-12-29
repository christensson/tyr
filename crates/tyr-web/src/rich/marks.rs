//! The markers of a list written again (SW-WEB-10): each item that stayed keeps its own as
//! written, its number, bullet, spaces and what it is indented by, and a new one is written
//! as those beside it. What a list means comes first: a marker is only kept where the item
//! stays at its depth, in a list of one kind, numbered in order from where the list started.

use super::lines::common;
use super::{Inline, Item, norm};

/// An item of a list as written.
pub(super) struct Shape<'a> {
    /// How deep it is nested, and whether its own list is numbered.
    pub depth: usize,
    pub ordered: bool,
    /// Its line up to its text.
    pub mark: &'a str,
    /// The blank lines before it.
    pub gap: Vec<&'a str>,
    /// Its lines, without the marker.
    pub lines: Vec<&'a str>,
}

/// Where an item is written.
pub(super) struct Place {
    /// What precedes its text, and the column its other lines start at.
    pub first: String,
    pub col: usize,
    pub blank: bool,
    /// The item it was, whose marker it has byte for byte.
    pub stays: Option<usize>,
}

/// The parts of a marker: `number` is empty of a bullet, `sign` the bullet or delimiter.
#[derive(Clone, Copy)]
struct Mark<'a> {
    indent: usize,
    number: &'a str,
    sign: char,
    pad: &'a str,
}

impl<'a> Mark<'a> {
    fn of(mark: &'a str) -> Mark<'a> {
        let t = mark.trim_start_matches(' ');
        let (number, rest) = t.split_at(t.bytes().take_while(u8::is_ascii_digit).count());
        let sign = rest.chars().next().unwrap_or('-');
        Mark {
            indent: mark.len() - t.len(),
            number,
            sign,
            pad: rest.strip_prefix(sign).unwrap_or(" "),
        }
    }

    /// The spaces after it, as they can stand in another marker: more than four would make
    /// the text code.
    fn spaces(&self) -> usize {
        match self.pad.len() {
            n @ 1..=4 if self.pad.bytes().all(|b| b == b' ') => n,
            _ => 1,
        }
    }
}

/// The largest number a marker can have.
const MOST: usize = 999_999_999;

/// For each of `now`, the item of `was` it came from. As many items: the one in its place.
/// Else the one that reads the same, in order, and between these the first in their order.
fn came_from(was: &[Option<Vec<Inline>>], now: &[Option<Vec<Inline>>]) -> Vec<Option<usize>> {
    if was.len() == now.len() {
        return (0..now.len()).map(Some).collect();
    }
    let mut from = vec![None; now.len()];
    let mut pairs = common(was, now);
    pairs.push((was.len(), now.len()));
    let (mut i, mut j) = (0, 0);
    for (a, b) in pairs {
        for k in 0..(a - i).min(b - j) {
            from[j + k] = Some(i + k);
        }
        if b < now.len() {
            from[b] = Some(a);
        }
        (i, j) = (a + 1, b + 1);
    }
    from
}

/// A list of `was`: its items, in order.
type List = Vec<usize>;

/// A list being written, its last item last.
struct Open<'a> {
    numbered: bool,
    /// The one of `was` it goes on with, and the one its new items are written as.
    list: Option<&'a List>,
    like: Option<&'a List>,
    sign: char,
    /// Every item has the same number, as in `1. 1. 1.`.
    alike: bool,
    /// How many items it has, whether all were in their places so far, and the last number.
    count: usize,
    in_order: bool,
    number: usize,
    /// Of the last item: the item of `was` its spaces are from, the column of its marker,
    /// where an item under it can start, and where its text does.
    spaced_as: Option<usize>,
    marker: usize,
    content: usize,
    col: usize,
    /// The item of `was` it is, and its marker's column.
    before: Option<(usize, usize)>,
}

/// Where each of `items` is written, a list whose items were `was`, which read as `read`.
/// `ordered`: whether the outer list is numbered now.
pub(super) fn places(
    was: &[Shape],
    read: &[Option<Vec<Inline>>],
    ordered: bool,
    items: &[Item],
) -> Vec<Place> {
    let now: Vec<Option<Vec<Inline>>> = items.iter().map(|i| Some(norm(&i.runs))).collect();
    let from = came_from(read, &now);
    let marks: Vec<Mark> = was.iter().map(|w| Mark::of(w.mark)).collect();
    // The lists of `was`, and which one each item is in.
    let (mut lists, mut list_of, mut open): (Vec<List>, Vec<usize>, Vec<usize>) =
        Default::default();
    for (k, w) in was.iter().enumerate() {
        open.truncate(w.depth + 1);
        if open.len() <= w.depth {
            open.push(lists.len());
            lists.push(Vec::new());
        }
        let at = open[open.len() - 1];
        lists[at].push(k);
        list_of.push(at);
    }
    let blanks = |l: &[usize]| l.len() > 1 && l[1..].iter().all(|k| !was[*k].gap.is_empty());
    let all_blank = blanks(&(0..was.len()).collect::<Vec<_>>());
    // A depth past the one above is one deeper.
    let mut depths: Vec<usize> = Vec::new();
    for i in items {
        depths.push(i.depth.min(depths.last().map_or(0, |d| d + 1)));
    }
    let numbered = |k: usize| {
        if depths[k] == 0 {
            ordered
        } else {
            items[k].ordered
        }
    };
    // The item of `was` it came from, still in a list of that kind at that depth.
    let same =
        |k: usize| from[k].filter(|o| (was[*o].depth, was[*o].ordered) == (depths[k], numbered(k)));
    // How many items stand with the one of the outer list at `at` of these depths, under it.
    let under = |depths: &mut dyn Iterator<Item = usize>| depths.take_while(|d| *d > 0).count();
    // Whether it and all under it are as they were, so that what these are indented by is,
    // also where it is less than its text: elsewhere they would nest otherwise.
    let whole = |at: usize| {
        let n = under(&mut depths[at + 1..].iter().copied());
        same(at).is_some_and(|w| {
            n == under(&mut was[w + 1..].iter().map(|w| w.depth))
                && (1..=n).all(|i| same(at + i) == Some(w + i))
        })
    };
    let mut as_it_was = false;
    let mut gone_on: Vec<usize> = Vec::new();
    let mut open: Vec<Open> = Vec::new();
    let mut out = Vec::new();
    for k in 0..items.len() {
        let (d, own) = (depths[k], same(k));
        open.truncate(d + 1);
        if open.get(d).is_some_and(|o| o.numbered != numbered(k)) {
            open.pop();
        }
        // A list begins: the one its first item that stayed is of, unless that one goes on
        // already.
        let mut ahead = None;
        if open.len() == d {
            ahead = (k..items.len())
                .take_while(|j| depths[*j] > d || depths[*j] == d && numbered(*j) == numbered(k))
                .find_map(|j| same(j).filter(|_| depths[j] == d));
            let top = (d == 0 && was.first().is_some_and(|w| w.ordered == ordered)).then_some(0);
            let list = top.or(ahead.map(|o| list_of[o]));
            let list = list.filter(|l| !gone_on.contains(l));
            gone_on.extend(list);
            let kind = |w: &Shape| w.ordered == numbered(k);
            let like = list
                .or_else(|| (was.iter().position(|w| w.depth == d && kind(w))).map(|o| list_of[o]))
                .or_else(|| was.first().filter(|w| kind(w)).map(|_| 0));
            let (list, like) = (list.map(|l| &lists[l]), like.map(|l| &lists[l]));
            let numbers = |l: &List| l.iter().map(|o| marks[*o].number).collect::<Vec<_>>();
            open.push(Open {
                numbered: numbered(k),
                list,
                like,
                sign: match like {
                    Some(l) => marks[l[0]].sign,
                    None if numbered(k) => '.',
                    None => '-',
                },
                alike: like.is_some_and(|l| {
                    let n = numbers(l);
                    n.len() > 1 && n.iter().all(|x| *x == n[0])
                }),
                count: 0,
                in_order: list.is_some(),
                number: 0,
                spaced_as: like.map(|l| l[0]),
                marker: 0,
                content: 0,
                col: 0,
                before: None,
            });
        }
        let above = d.checked_sub(1).map(|p| (open[p].content, open[p].col));
        let o = &mut open[d];
        // Its number: as written while every item of the list is where it was.
        let first = o.count == 0;
        o.in_order &= own.is_some() && o.list.and_then(|l| l.get(o.count)).copied() == own;
        let written = own.filter(|_| o.in_order).map(|w| marks[w].number);
        let starts = || o.list.and_then(|l| marks[l[0]].number.parse().ok());
        o.number = match written.and_then(|n| n.parse().ok()) {
            Some(n) => n,
            None if first => starts().unwrap_or(1),
            None => (o.number + usize::from(!o.alike)).min(MOST),
        };
        let number = match (o.numbered, written) {
            (false, _) => String::new(),
            (true, Some(n)) => n.to_string(),
            (true, None) => o.number.to_string(),
        };
        // The spaces after it: its own, else of the item before it. With another count of
        // digits, those of an item that has as many, else as many less as there are more
        // digits, so that the texts stay in line.
        let spaced_as = own.or(o.spaced_as);
        let has_text = |w: usize| was[w].lines.iter().any(|l| !l.trim().is_empty());
        let as_written = own.filter(|w| marks[*w].number == number && has_text(*w));
        let pad = match (as_written, spaced_as.map(|w| marks[w])) {
            (Some(w), _) => marks[w].pad.to_string(),
            (None, None) => " ".to_string(),
            (None, Some(m)) => {
                let more = number.len().saturating_sub(m.number.len());
                let as_long = (o.like.into_iter().flatten())
                    .map(|w| marks[*w])
                    .find(|x| x.number.len() == number.len());
                let n = match as_long {
                    _ if number.len() == m.number.len() => m.spaces(),
                    Some(x) => x.spaces(),
                    None => m.spaces().saturating_sub(more).max(1),
                };
                " ".repeat(n)
            }
        };
        // The item before it in its list, and where that stands.
        let before = own
            .and_then(|w| lists[list_of[w]].iter().rev().find(|x| **x < w))
            .map(|x| (*x, marks[*x].indent));
        // Its marker's column: where it was, if it is still nested the same there.
        let fits = |i: &usize| {
            let (content, col) = above.unwrap_or_default();
            let from = if as_it_was { content } else { col };
            // Out of line with the item before it only where it was so.
            let in_line =
                *i == o.marker || as_it_was || d == 0 && before.is_some() && o.before == before;
            (from..=content + 3).contains(i) && (first || *i < o.content && in_line)
        };
        let was_at = [own, ahead].into_iter().flatten().map(|w| marks[w].indent);
        let indent = was_at.clone().find(fits).unwrap_or(match first {
            true => above.map_or(0, |(_, col)| col),
            false => o.marker,
        });
        let width = number.len() + 1;
        let spaces = Mark {
            indent,
            number: "",
            sign: o.sign,
            pad: &pad,
        }
        .spaces();
        (o.marker, o.content) = (indent, indent + width + 1);
        o.col = indent + width + spaces;
        o.before = own.map(|w| (w, indent));
        o.spaced_as = spaced_as;
        o.count += 1;
        let line = format!("{}{number}{}{pad}", " ".repeat(indent), o.sign);
        // A blank line before it stays, also one before an item gone from there; a new item
        // has one in a list where every item has.
        let blank = match own.or(from[k]) {
            _ if k == 0 => false,
            // Right under a line of text only a list that starts at 1 is one.
            _ if first && o.numbered && o.number != 1 => true,
            Some(w) if was.len() == items.len() => !was[w].gap.is_empty(),
            // What stood before the list stands before its new first item.
            Some(w) if !first && lists[list_of[w]][0] == w => {
                all_blank || blanks(&lists[list_of[w]])
            }
            at => {
                let last = from[..k].iter().rev().find_map(|f| *f).map_or(0, |f| f + 1);
                let left = at.is_some_and(|w| {
                    (last..=w).any(|x| !was[x].gap.is_empty() && was[x].depth <= was[w].depth)
                });
                let new = at.is_none() || from[k - 1].is_none();
                left || new && (all_blank || !first && o.like.is_some_and(|l| blanks(l)))
            }
        };
        let stays = from[k].filter(|w| was[*w].mark == line);
        if d == 0 {
            as_it_was = stays.is_some() && whole(k);
        }
        out.push(Place {
            stays,
            first: line,
            col: o.col,
            blank,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::{Edited, Item, Kind, blocks, list_items, same_items, text, write_block};

    /// `src`, a list, with its items changed by `edit`.
    fn edited(src: &str, edit: impl Fn(&mut Vec<Item>)) -> String {
        let Kind::List { ordered } = blocks(src).0[0].kind else {
            panic!("{src}");
        };
        let mut items = list_items(src).unwrap();
        edit(&mut items);
        write_block(&Edited::List { ordered, items }, Some(src))
    }

    fn new(like: &Item, s: &str) -> Item {
        Item {
            runs: vec![text(s)],
            ..like.clone()
        }
    }

    /// <tyr-item id="f66375f7-b37c-411a-9c6c-87e4aea46b89" type="unittest">
    /// An edited list keeps its markers as written: the same number for every item, numbers
    /// with gaps, a list that starts at 3, also a nested one, the bullet of each list, the
    /// spaces after a marker, what it is indented by and its blank lines. A word changed in
    /// an item changes that line alone; an item added or taken out is numbered in order, or
    /// alike where all were, and written as those beside it.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_list_keeps_its_markers() {
        // A word changed in one item: that line alone, whatever the markers are.
        for src in [
            "1. a\n1. b\n1.  c\n1. d",
            "7) a\n9) b\n9) c",
            "*   a\n    - b\n    - c\n*   d",
            "- a\n\n  3. b\n  4. c\n- d",
            "  - a\n- b\n   - c",
            "- a\n\n- b\n- c\n\n  * d",
            "08. a\n09. b",
            "- a\n\n\n- b\n  \n- c",
            "-      a\n- b",
        ] {
            assert_eq!(edited(src, |_| ()), src);
            for (k, l) in src
                .lines()
                .enumerate()
                .filter(|(_, l)| !l.trim().is_empty())
            {
                let at = src.lines().take(k).filter(|l| !l.trim().is_empty()).count();
                let out = edited(src, |i| i[at] = new(&i[at], "new words"));
                let own = format!("{}new words", &l[..l.len() - 1]);
                let lines = src.lines().enumerate();
                let want: Vec<&str> = lines.map(|(j, x)| if j == k { &own } else { x }).collect();
                assert_eq!(out, want.join("\n"));
            }
        }
        // Spaces at the ends of the lines of an item not changed.
        let out = edited("- a  \n- b \n- c", |i| i[2] = new(&i[2], "x"));
        assert_eq!(out, "- a  \n- b \n- x");
        // Added at the start, in the middle and at the end, and taken out.
        let add = |src: &str, at: usize| {
            edited(src, |i| {
                let x = new(&i[at.min(i.len() - 1)], "x");
                i.insert(at, x);
            })
        };
        let drop = |src: &str, at: usize| {
            edited(src, |i| {
                i.remove(at);
            })
        };
        let alike = "1. a\n1. b\n1. c";
        for (at, want) in [
            (0, "1. x\n1. a\n1. b\n1. c"),
            (1, "1. a\n1. x\n1. b\n1. c"),
            (3, "1. a\n1. b\n1. c\n1. x"),
        ] {
            assert_eq!(add(alike, at), want);
        }
        let from_3 = "3. a\n4. b\n5. c";
        assert_eq!(add(from_3, 0), "3. x\n4. a\n5. b\n6. c");
        assert_eq!(add(from_3, 1), "3. a\n4. x\n5. b\n6. c");
        assert_eq!(drop(from_3, 0), "3. b\n4. c");
        assert_eq!(add("7) a\n9) b\n9) c", 3), "7) a\n9) b\n9) c\n10) x");
        assert_eq!(add("*   a\n*   b", 2), "*   a\n*   b\n*   x");
        let nested = "- a\n\n  3) b\n  4) c\n- d";
        assert_eq!(drop(nested, 1), "- a\n\n  3) c\n- d");
        assert_eq!(add(nested, 2), "- a\n\n  3) b\n  4) x\n  5) c\n- d");
        let above = edited(nested, |i| i.insert(1, new(&i[1], "x")));
        assert_eq!(above, "- a\n\n  3) x\n  4) b\n  5) c\n- d");
        // Two lists of two bullets that become one have one.
        assert_eq!(drop("- a\n  * b\n- c\n  + d", 2), "- a\n  * b\n  * d");
        // From 9 to 10 items the texts stay in line, and back.
        let nine: Vec<String> = (1..10).map(|n| format!("{n}.  i{n}")).collect();
        let ten = add(&nine.join("\n"), 9);
        assert!(ten.ends_with("\n9.  i9\n10. x"), "{ten}");
        let ten: Vec<String> = (1..11).map(|n| format!("{n}. i{n}")).collect();
        assert!(drop(&ten.join("\n"), 0).ends_with("\n8. i9\n9. i10"));
        // Blank lines: where they were, and before a new item where each has one.
        assert_eq!(add("- a\n\n- b", 1), "- a\n\n- x\n\n- b");
        assert_eq!(add("- a\n\n- b\n- c", 3), "- a\n\n- b\n- c\n- x");
        assert_eq!(drop("- a\n\n- b\n- c", 1), "- a\n\n- c");
        let loose = "- a\n  - b\n\n- c";
        assert_eq!(add(loose, 3), "- a\n  - b\n\n- c\n\n- x");
        // An item nested by Tab starts a list of its own, and the next takes its number.
        let tab = |src| edited(src, |i| i[1].depth = 1);
        assert_eq!(tab("1. a\n2. b\n3. c"), "1. a\n   1. b\n2. c");
        assert_eq!(tab("*   a\n*   b\n*   c"), "*   a\n    *   b\n*   c");
        // Lines of an item stay as they were, also beside a new one.
        let lines = "- a\nmore\n-  b\n   and more";
        assert_eq!(add(lines, 2), format!("{lines}\n-  x"));
    }

    /// <tyr-item id="04e02ce9-5df3-4136-9355-384914c5c8a1" type="unittest">
    /// Whatever is done to a list, what is written reads as the items the editor had, each at
    /// its depth in a list of its kind, and is drawn as they are when written with plain
    /// markers: tried with 2,000 lists of any markers, each changed in one to three places
    /// (an item added, taken out, changed, nested or taken out of its list).
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_kept_marker_never_changes_a_list() {
        let mut seed = 42u64;
        let mut dice = move |n: usize| {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        // Items of one list are of one kind, as in the editor.
        fn of_one_kind(items: &mut [Item]) {
            let mut open: Vec<bool> = Vec::new();
            for i in items {
                i.depth = i.depth.min(open.len());
                open.truncate(i.depth + 1);
                match open.get(i.depth) {
                    Some(o) => i.ordered = *o,
                    None => open.push(i.ordered),
                }
            }
        }
        let drawn = |md: &str| {
            let html = crate::md::render(md, &(), false);
            let html = html.replace("<p>", "").replace("</p>", "");
            let mut parts = html.split(" start=\"");
            let mut out = parts.next().unwrap_or("").to_string();
            parts.for_each(|p| out.push_str(p.split_once('"').map_or("", |p| p.1)));
            // What a browser shows: of many spaces one, none at an item's start.
            let out = out.split_whitespace().collect::<Vec<_>>().join(" ");
            out.replace("<li> ", "<li>")
        };
        let (mut tried, mut kept) = (0, 0);
        while tried < 2_000 {
            // A list of any markers: what each depth is written with, and where it stands.
            let mut src = String::new();
            let mut open: Vec<(usize, usize, bool, char, usize, usize)> = Vec::new();
            for k in 0..1 + dice(7) {
                let d = dice(open.len() + 1).min(3);
                open.truncate(d + 1);
                let from = d.checked_sub(1).map_or(0, |p| open[p].1);
                if open.len() == d {
                    let ordered = dice(2) == 0;
                    let sign = if ordered {
                        ['.', ')'][dice(2)]
                    } else {
                        ['-', '*', '+'][dice(3)]
                    };
                    open.push((0, usize::MAX, ordered, sign, dice(11), dice(3)));
                }
                let o = &mut open[d];
                o.0 = Some(from + dice(4)).filter(|i| *i < o.1).unwrap_or(from);
                let number = if o.2 { o.4.to_string() } else { String::new() };
                o.4 += o.5;
                o.1 = o.0 + number.len() + 2;
                let gap = match k {
                    0 => "",
                    _ if dice(4) == 0 => "\n\n",
                    _ => "\n",
                };
                let pad = " ".repeat(1 + [0, 0, 1, 2, 3, 5][dice(6)]);
                src += &format!("{gap}{}{number}{}{pad}i{k}", " ".repeat(o.0), o.3);
            }
            let Some(Kind::List { ordered }) = blocks(&src).0.first().map(|b| b.kind) else {
                continue;
            };
            let Some(mut items) = list_items(&src).filter(|_| blocks(&src).0.len() == 1) else {
                continue;
            };
            assert_eq!(edited(&src, |_| ()), src);
            let as_it_is = Edited::List {
                ordered,
                items: items.clone(),
            };
            // Markers out of line are two lists to the viewer, whatever is done to them.
            let in_line = drawn(&src) == drawn(&write_block(&as_it_is, None));
            tried += usize::from(in_line);
            for n in 0..1 + dice(3) {
                let k = dice(items.len());
                match dice(5) {
                    0 => items.insert(k + dice(2), new(&items[k], &format!("new{n}"))),
                    1 if items.len() > 1 => std::mem::drop(items.remove(k)),
                    2 if k > 0 => items[k].depth += 1,
                    3 if items[k].depth > 0 => items[k].depth -= 1,
                    _ => items[k].runs = vec![text(&format!("other{n} words"))],
                }
            }
            items[0].depth = 0;
            items[0].ordered = ordered;
            of_one_kind(&mut items);
            let e = Edited::List {
                ordered,
                items: items.clone(),
            };
            let (out, plain) = (write_block(&e, Some(&src)), write_block(&e, None));
            let back = list_items(&out);
            assert!(
                back.is_some_and(|b| same_items(&b, &items)),
                "{src}\n--\n{out}"
            );
            if in_line {
                assert_eq!(drawn(&out), drawn(&plain), "{src}\n--\n{out}");
            }
            kept += out.lines().filter(|l| src.lines().any(|w| w == *l)).count();
        }
        assert!(kept > 3_000, "{kept}");
    }
}
