//! What to do about a merge conflict in the list of known gaps. Git writes a line that both
//! sides have, such as `- missing: …`, once above the conflict, so that both sides joined
//! can be no list, or one that accepts a gap for another rule. So the advice is tried on the
//! text first: followed to the letter, the list must accept what both sides accept.

use std::collections::BTreeSet;

use super::{Entry, Missing, Problem, parse};
use crate::scan::yaml_conflict::{Conflict, Keep, LEFT_OVER, conflicts, left_over, resolved};

/// How many conflicts of one list are each tried on their own; each takes a reading of the
/// whole text.
const TRIED: usize = 20;

/// What to do about one conflict.
#[derive(Clone, PartialEq)]
enum Way {
    /// Both sides, as they are.
    Joined,
    /// Both sides, the second after a copy of the lines from the last `- missing:` above.
    Apart,
    /// One side.
    One,
}

/// A gap that a list accepts, and why.
type Gap = (String, Option<String>, String, String);

fn gaps(entries: &[Entry]) -> BTreeSet<Gap> {
    let words = |m: &Missing| match m.clone() {
        Missing::Field(f) => format!("field {f}"),
        // Names in any order mean the same.
        Missing::Link {
            incoming,
            mut links,
            mut others,
        } => {
            links.sort();
            others.sort();
            format!("{incoming} {links:?} {others:?}")
        }
    };
    (entries.iter())
        .flat_map(|e| {
            let words = words(&e.missing);
            (e.items.iter()).map(move |i| {
                let (project, id) = (i.project.clone(), i.id.clone());
                (words.clone(), project, id, e.reason.clone())
            })
        })
        .collect()
}

/// The lines from the last `- missing:` above the conflict `c` of `text`: where they begin.
fn shared(text: &str, c: &Conflict) -> Option<usize> {
    let mut at = c.start();
    for line in text[..c.start()].split_inclusive('\n').rev() {
        at -= line.len();
        let entry = line.trim_start().strip_prefix("- ").map(str::trim_start);
        if entry.is_some_and(|l| l.starts_with("missing:")) {
            return Some(at);
        }
    }
    None
}

/// What the list `text` accepts; `None` when it is none, also with a marker line in it still.
fn accepted(text: &str, own: Option<&str>) -> Option<BTreeSet<Gap>> {
    #[cfg(test)]
    crate::growth::step();
    // (Not parsed: that would look at the conflicts inside of it, and at those inside of these.)
    match left_over(text) {
        Some(_) => None,
        None => Some(gaps(&parse(text, own).ok()?)),
    }
}

fn way(text: &str, all: &[Conflict], ways: &[Way], own: Option<&str>) -> Option<BTreeSet<Gap>> {
    let copied: Option<Vec<&str>> = (all.iter().zip(ways))
        .map(|(c, w)| match w {
            // Not with another conflict in them.
            Way::Apart => (shared(text, c).map(|from| &text[from..c.start()]))
                .filter(|lines| left_over(lines).is_none()),
            _ => Some(""),
        })
        .collect();
    let copied = copied?;
    let text = resolved(text, all, |k| match ways[k] {
        Way::One => Keep::First,
        _ => Keep::Both(copied[k].to_string()),
    })?;
    accepted(&text, own)
}

/// The mistakes in `text` for its merge conflicts, each with what to do; `None` when no
/// marker line is in it.
pub(super) fn told(text: &str, own: Option<&str>) -> Option<Vec<Problem>> {
    let problem = |line: usize, message: String| Problem {
        line,
        col: 1,
        message,
    };
    let all = conflicts(text);
    if all.is_empty() {
        return left_over(text).map(|line| vec![problem(line, LEFT_OVER.into())]);
    }
    let side =
        |keep: fn() -> Keep| resolved(text, &all, |_| keep()).and_then(|t| accepted(&t, own));
    let sides = (side(|| Keep::First), side(|| Keep::Second));
    // One side that is right with its reasons cannot be joined with one that is not.
    let same = |a: &BTreeSet<Gap>, b: &BTreeSet<Gap>| {
        let bare = |s: &BTreeSet<Gap>| -> BTreeSet<_> {
            (s.iter())
                .map(|(m, p, i, _)| (m.clone(), p.clone(), i.clone()))
                .collect()
        };
        bare(a) == bare(b)
    };
    let (ways, alike) = match &sides {
        (Some(a), Some(b)) => {
            let both: BTreeSet<Gap> = a.union(b).cloned().collect();
            let holds = |ways: &[Way]| way(text, &all, ways, own).as_ref() == Some(&both);
            (ways_of(text, &all, own, holds), same(a, b))
        }
        _ => (vec![Way::One; all.len()], false),
    };
    let lines: Vec<&str> = text.lines().collect();
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let said = |c: &Conflict, w: &Way| {
        let delete = c.delete();
        match w {
            Way::Joined => format!("keep the lines of both sides and {delete}"),
            Way::Apart => {
                let from = shared(text, c).map_or(1, line_of);
                let to = c.lines.0 - 1;
                let middle = c.middle().map_or(c.lines.0, line_of);
                let what = match from == to {
                    true => format!(
                        "line {from}, `{}`, is of both: copy it",
                        lines[from - 1].trim()
                    ),
                    false => format!("lines {from} to {to} are of both: copy them"),
                };
                format!(
                    "both sides are an entry of their own, and {what} below the `=======` (line \
                     {middle}), then {delete}"
                )
            }
            Way::One => {
                let side = match (&sides, all.len()) {
                    ((Some(_), None), _) => "the first side",
                    ((None, Some(_)), _) => "the second side",
                    (_, 1) => "one side",
                    // Not one of here and the other there, which nobody has read together.
                    _ => "the same side in every conflict of this file",
                };
                let rest = match alike {
                    true => ": both accept the same gaps, for other reasons",
                    false => {
                        ", then add the gaps that only the other accepts again (`tyr \
                         known-gaps --add ITEM --rule RULE --reason WHY`, or with `--field FIELD`)"
                    }
                };
                format!("keep {side} and {delete}{rest}")
            }
        }
    };
    Some(
        (all.iter().zip(&ways))
            .map(|(c, w)| {
                let what = format!(
                    "a merge conflict is not resolved (to line {}): {}",
                    c.lines.1,
                    said(c, w)
                );
                problem(c.lines.0, what)
            })
            .collect(),
    )
}

/// The way of each of the conflicts `all` that, followed together, `holds` what both sides
/// accept; one side of each where there is none.
fn ways_of(
    text: &str,
    all: &[Conflict],
    own: Option<&str>,
    holds: impl Fn(&[Way]) -> bool,
) -> Vec<Way> {
    let joined = vec![Way::Joined; all.len()];
    if holds(&joined) {
        return joined;
    }
    let apart = vec![Way::Apart; all.len()];
    if holds(&apart) {
        return apart;
    }
    // Some so, some so: each alone, with the first side of the others.
    let one = vec![Way::One; all.len()];
    if all.len() == 1 || all.len() > TRIED {
        return one;
    }
    let mixed: Vec<Way> = (0..all.len())
        .map(|k| {
            let alone = |w: Way| {
                let mut ways = one.clone();
                ways[k] = w;
                way(text, all, &ways, own)
            };
            let wanted = resolved(text, all, |j| match j == k {
                true => Keep::Second,
                false => Keep::First,
            })
            .and_then(|t| accepted(&t, own));
            let (Some(a), Some(b)) = (way(text, all, &one, own), wanted) else {
                return Way::One;
            };
            let both = Some(a.union(&b).cloned().collect());
            [Way::Joined, Way::Apart]
                .into_iter()
                .find(|w| alone(w.clone()) == both)
                .unwrap_or(Way::One)
        })
        .collect();
    match !mixed.contains(&Way::One) && holds(&mixed) {
        true => mixed,
        false => one,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(reason: &str, items: &[usize]) -> String {
        let items: String = (items.iter())
            .map(|n| format!("      - {n:08}-0000-4000-8000-000000000000\n"))
            .collect();
        format!("    reason: {reason}\n    items:\n{items}")
    }

    fn item(n: usize) -> String {
        format!("      - {n:08}-0000-4000-8000-000000000000\n")
    }

    fn sides(a: &str, b: &str) -> String {
        format!("<<<<<<< HEAD\n{a}=======\n{b}>>>>>>> side\n")
    }

    const MISSING: &str = "  - missing: incoming verifies from test\n";

    /// <tyr-item id="5e0a94c7-2b8d-4f16-93a1-d7c84e6f0b52" type="unittest">
    /// What the message on a conflict in the list of known gaps says: each of several
    /// conflicts what fits it; the lines that both sides share when there are more than one;
    /// the side that can be read when the other cannot; one side in every conflict of a file
    /// where nothing gives the gaps of both; and a marker line that is left alone.
    /// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_conflict_in_the_list_says_what_to_do() {
        let head = format!("gaps:\n{MISSING}{}", entry("Later.", &[1]));
        let joined = "keep the lines of both sides and delete the marker lines";
        let one = ", then add the gaps that only the other accepts again (`tyr known-gaps --add ";
        let every = "keep the same side in every conflict of this file and delete the marker lines";
        for (text, says) in [
            // One of items, one of whole entries.
            (
                head.clone()
                    + &sides(&item(2), &item(3))
                    + MISSING
                    + &sides(&entry("In May.", &[4]), &entry("Bought.", &[5])),
                vec![
                    (6, joined.to_string()),
                    (
                        12,
                        "both sides are an entry of their own, and line 11, `- missing: incoming \
                         verifies from test`, is of both: copy it below the `=======` (line 16), \
                         then delete the marker lines"
                            .into(),
                    ),
                ],
            ),
            // A comment is shared too.
            (
                head.clone()
                    + MISSING
                    + "    # Asked in the review.\n"
                    + &sides(&entry("In May.", &[4]), &entry("Bought.", &[5])),
                vec![(
                    8,
                    "both sides are an entry of their own, and lines 6 to 7 are of both: copy \
                     them below the `=======` (line 12), then"
                        .into(),
                )],
            ),
            // The second side cannot be read.
            (
                head.clone() + &sides(&item(2), "      - R-3\n"),
                vec![(
                    6,
                    format!("keep the first side and delete the marker lines{one}"),
                )],
            ),
            // An item of the entry above beside a new entry, and another conflict.
            (
                head.clone()
                    + &sides(&format!("{MISSING}{}", entry("In May.", &[4])), &item(3))
                    + MISSING
                    + &sides(&entry("In June.", &[6]), &entry("Bought.", &[7])),
                vec![(6, format!("{every}{one}")), (15, every.into())],
            ),
        ] {
            for text in [text.clone(), text.replace('\n', "\r\n")] {
                let found = told(&text, None).unwrap();
                assert_eq!(found.len(), says.len(), "{found:?}");
                for (p, (line, says)) in found.iter().zip(&says) {
                    let what = p.message.split_once("): ").unwrap().1;
                    assert!(p.line == *line && what.starts_with(says), "{says}\n{p:?}");
                }
            }
        }
        let left = told(&head.replace("gaps:\n", "gaps:\n=======\n"), None).unwrap();
        assert!(left[0].line == 2 && left[0].message == LEFT_OVER);
        assert_eq!(told(&head, None), None);
    }

    /// <tyr-item id="a3d61f08-9c42-4e7b-85d0-1b6e97c2f4a9" type="unittest">
    /// The advice for a list with many conflicts is tried on the whole text a few times, not
    /// once for each: sixteen times as many take less than 64 times the allocations, where
    /// both sides joined are right and where nothing is.
    /// <tyr-link type="verifies" target="749054ae-e0ca-4f56-9e98-e79fb30aa94f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_conflicts_in_the_list_take_linear_time() {
        use crate::alloc_count::allocations;
        let list = |n: usize, apart: bool| -> String {
            let more = |i: usize| match apart {
                // An item of the entry above, which joined would be of the new one.
                true => {
                    let new = format!("{MISSING}{}", entry("New.", &[4 * i + 1]));
                    sides(&new, &item(4 * i + 2))
                }
                false => sides(&item(4 * i + 1), &item(4 * i + 2)),
            };
            let of = |i: usize| format!("{MISSING}{}{}", entry("Later.", &[4 * i]), more(i));
            format!("gaps:\n{}", (0..n).map(of).collect::<String>())
        };
        for apart in [false, true] {
            let run = |t: &str| {
                let found = told(t, None).unwrap();
                let wanted = if apart {
                    "keep the same side"
                } else {
                    "keep the lines"
                };
                assert!(
                    found.iter().all(|p| p.message.contains(wanted)),
                    "{found:?}"
                );
            };
            let (small, large) = (list(25, apart), list(400, apart));
            let (_, a) = allocations(|| run(&small));
            let (_, b) = allocations(|| run(&large));
            assert!(b < a * 64, "{a} and {b}");
        }
    }

    /// <tyr-item id="29b343fe-ccd7-453a-9d95-96770a5ccd61" type="unittest">
    /// Marker lines nested in each other, as an editor may leave them, take a few readings of
    /// the list, not twice as many for each level.
    /// <tyr-link type="verifies" target="a578c002-e855-4714-b9ee-8b69b13a6375"></tyr-link>
    /// </tyr-item>
    #[test]
    fn nested_conflicts_take_a_few_readings() {
        let nested = "<<<<<<< a\n".repeat(30) + &"=======\n>>>>>>> b\n".repeat(30);
        let (told, steps) = crate::growth::steps(|| told(&nested, None));
        assert_eq!(told.unwrap().len(), 1);
        assert!(steps < 200, "{steps} steps");
    }
}
