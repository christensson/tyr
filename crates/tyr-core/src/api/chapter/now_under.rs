//! The items and headings that stand under another heading after a change of a document's
//! headings: a heading added, taken out or given another level. They are named, never refused;
//! what a chapter's move does is said by the move itself ([`super::ChapterMove::takes`]).

use std::collections::{BTreeMap, BTreeSet};

use super::links::{Change, Step};
use crate::api::Workspace;
use crate::edit::places::{Stand, outline_in};

/// What stands under another heading than before.
#[derive(
    Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct NowUnder {
    /// The heading; none: they stand under no heading.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
    /// The items (key, else short id) and headings right under it, the first ones of many.
    pub names: Vec<String>,
    /// How many more there are.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub more: usize,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// So many are named, or one more where that is all.
const NAMED: usize = 2;

impl NowUnder {
    /// In words, before the change or, `done`, after it.
    pub fn line(&self, done: bool) -> String {
        let names = match (self.more, self.names.split_last()) {
            (0, Some((last, first))) if !first.is_empty() => {
                format!("{} and {last}", first.join(", "))
            }
            (0, _) => self.names.concat(),
            (n, _) => format!("{} and {n} more", self.names.join(", ")),
        };
        let under = self.heading.as_deref().unwrap_or("no heading");
        match (done, self.names.len() + self.more) {
            (true, 1) => format!("{names} stands under {under} now"),
            (true, _) => format!("{names} stand under {under} now"),
            (false, _) => format!("{names} would then stand under {under}"),
        }
    }
}

/// The heading something stood under before the steps.
#[derive(Debug, Clone, PartialEq)]
enum Was {
    /// None.
    Top,
    /// The number in the file.
    At(String, usize),
    /// One with this text that a step took out.
    Gone(String),
}

/// Where the headings and items of the files of a step are after it.
struct Carried {
    was: BTreeMap<String, Vec<Stand>>,
    now: BTreeMap<String, Vec<Stand>>,
    /// Number `n` of a file before the step, by where it is then.
    to: BTreeMap<(String, usize), (String, usize)>,
}

impl Carried {
    fn new(ws: &Workspace, step: &Step) -> Option<Carried> {
        let model = &ws.project().model;
        let of = |file: &str, text: &Option<String>| match text {
            Some(t) => Some(outline_in(model, &model.root.join(file), t).ok()?.stands()),
            None => Some(Vec::new()),
        };
        let (mut was, mut now) = (BTreeMap::new(), BTreeMap::new());
        for t in &step.texts {
            was.insert(t.file.clone(), of(&t.file, &t.was)?);
            now.insert(t.file.clone(), of(&t.file, &t.now)?);
        }
        let (first, last) = (&step.texts.first()?.file, &step.texts.last()?.file);
        let mut to = BTreeMap::new();
        match step.change {
            Change::Edited => {
                for (a, b) in same(&was[first], &now[first]) {
                    to.insert((first.clone(), a), (first.clone(), b));
                }
            }
            Change::Moved {
                was: from, now: at, ..
            } => {
                let start = was[first].iter().position(|s| s.line == Some(from))?;
                let own = now[last].iter().position(|s| s.line == Some(at))?;
                // What does not go along keeps its order.
                let left = match first == last {
                    true => now[last].len(),
                    false => now[first].len(),
                };
                let count = match first == last {
                    true => block(&was[first], start),
                    false => was[first].len().checked_sub(left)?,
                };
                for (file, all) in &was {
                    for n in 0..all.len() {
                        let in_first = file == first;
                        let then = if in_first && (start..start + count).contains(&n) {
                            (last.clone(), own + n - start)
                        } else {
                            let k = if in_first && n >= start { n - count } else { n };
                            let below = file == last && k >= own;
                            (file.clone(), if below { k + count } else { k })
                        };
                        to.insert((file.clone(), n), then);
                    }
                }
            }
        }
        Some(Carried { was, now, to })
    }

    /// The heading `was` after the step.
    fn heading(&self, was: &Was) -> Was {
        let Was::At(file, n) = was else {
            return was.clone();
        };
        let Some(all) = self.was.get(file) else {
            return was.clone();
        };
        match self.to.get(&(file.clone(), *n)) {
            Some((f, n)) => Was::At(f.clone(), *n),
            None => Was::Gone(all[*n].name.clone()),
        }
    }
}

/// How many of `all` belong to the chapter of the heading `k`, itself included.
fn block(all: &[Stand], k: usize) -> usize {
    let level = all[k].level;
    let ends = |s: &Stand| s.level.is_some() && s.level <= level;
    1 + all[k + 1..].iter().take_while(|s| !ends(s)).count()
}

/// The pairs of numbers that are the same item or heading before and after an edit of the
/// prose. It changes no item, so that the headings between two items are compared alone:
/// those at the end and the start that are equal, then those of the same text, and where as
/// many others are left, they have new names.
fn same(was: &[Stand], now: &[Stand]) -> Vec<(usize, usize)> {
    let pieces = |all: &[Stand]| {
        let mut out = vec![Vec::new()];
        let mut items = Vec::new();
        for (n, s) in all.iter().enumerate() {
            match s.id {
                Some(_) => {
                    items.push(n);
                    out.push(Vec::new());
                }
                None => out.last_mut().expect("one at least").push(n),
            }
        }
        (items, out)
    };
    let ((items_was, heads_was), (items_now, heads_now)) = (pieces(was), pieces(now));
    let mut out: Vec<(usize, usize)> = items_was.into_iter().zip(items_now).collect();
    for (mut a, mut b) in heads_was.into_iter().zip(heads_now) {
        let equal =
            |x: usize, y: usize| (was[x].level, &was[x].name) == (now[y].level, &now[y].name);
        while let (Some(&x), Some(&y)) = (a.last(), b.last())
            && equal(x, y)
        {
            out.push((x, y));
            a.pop();
            b.pop();
        }
        for by_level in [true, false] {
            a.retain(|&x| {
                let found = (b.iter())
                    .position(|&y| equal(x, y) || !by_level && was[x].name == now[y].name);
                if let Some(k) = found {
                    out.push((x, b.remove(k)));
                }
                found.is_none()
            });
        }
        if a.len() == b.len() {
            out.extend(a.into_iter().zip(b));
        }
    }
    out
}

/// What stands under another heading after the `steps`, taken in turn as one change, than
/// before them, by the heading and in the order of the documents: not what a chapter's move
/// among them did, and not the item `new`, which the change made.
pub(crate) fn now_under(ws: &Workspace, steps: &[Step], new: Option<&str>) -> Vec<NowUnder> {
    // Headings of the levels there were have at most new names, and no file is parsed for it.
    let levels = |t: &Option<String>| -> Vec<usize> {
        (crate::markdown::headings(t.as_deref().unwrap_or_default()).into_iter())
            .map(|(_, level, _)| level)
            .collect()
    };
    let edits = |s: &Step| matches!(s.change, Change::Edited);
    if !(steps.iter()).any(|s| edits(s) && s.texts.iter().any(|t| levels(&t.was) != levels(&t.now)))
    {
        return Vec::new();
    }
    let mut latest: BTreeMap<String, Vec<Stand>> = BTreeMap::new();
    // What stands elsewhere than before the first step, and where it stood.
    let mut moved: BTreeMap<(String, usize), Was> = BTreeMap::new();
    // The headings that an edit made: they stood nowhere.
    let mut made: BTreeSet<(String, usize)> = BTreeSet::new();
    for step in steps {
        let Some(c) = Carried::new(ws, step) else {
            return Vec::new();
        };
        let at = |file: &str, s: &Stand| match s.under {
            Some(n) => Was::At(file.to_string(), n),
            None => Was::Top,
        };
        let mut then = BTreeMap::new();
        for (file, all) in &c.was {
            for (n, s) in all.iter().enumerate() {
                let before = moved.remove(&(file.clone(), n));
                let Some((f, k)) = c.to.get(&(file.clone(), n)) else {
                    continue;
                };
                let now = at(f, &c.now[f][*k]);
                let stays = c.heading(&at(file, s)) == now;
                let back = |gone: &str| match &now {
                    Was::At(f, n) => c.now[f][*n].name == gone,
                    _ => false,
                };
                let was = match &before {
                    // Under the heading that an edit before took out, written again.
                    Some(Was::Gone(t)) if !stays && back(t) => continue,
                    Some(was) => c.heading(was),
                    None => c.heading(&at(file, s)),
                };
                if was != now && (stays || edits(step)) {
                    then.insert((f.clone(), *k), was);
                }
            }
        }
        let kept: BTreeSet<&(String, usize)> = c.to.values().collect();
        let mut new: BTreeSet<(String, usize)> = (c.now.iter())
            .flat_map(|(f, all)| (0..all.len()).map(|n| (f.clone(), n)))
            .filter(|at| !kept.contains(at))
            .collect();
        for at in std::mem::take(&mut made) {
            match c.was.contains_key(&at.0) {
                true => new.extend(c.to.get(&at).cloned()),
                false => drop(new.insert(at)),
            }
        }
        made = new;
        moved.extend(then);
        latest.extend(c.now);
    }
    let mut out: Vec<((&str, Option<usize>), NowUnder)> = Vec::new();
    for (file, n) in moved.keys() {
        let all = &latest[file];
        let s = &all[*n];
        if new.is_some() && s.id.as_deref() == new || made.contains(&(file.clone(), *n)) {
            continue;
        }
        let key = (file.as_str(), s.under);
        let k = (out.iter().position(|(k, _)| *k == key)).unwrap_or_else(|| {
            let heading = s.under.map(|n| all[n].label.clone());
            let (names, more) = (Vec::new(), 0);
            out.push((
                key,
                NowUnder {
                    heading,
                    names,
                    more,
                },
            ));
            out.len() - 1
        });
        out[k].1.names.push(s.label.clone());
    }
    (out.into_iter())
        .map(|(_, mut u)| {
            if u.names.len() > NAMED + 1 {
                u.more = u.names.len() - NAMED;
                u.names.truncate(NAMED);
            }
            u
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use crate::api::{Access, Workspace, create, document};
    use serde_json::{Value, json};

    const DOC: &str = "# Doc\n\nIntro.\n\n{1}{2}{3}## Next\n\n{4}### Sub\n\n{5}{6}{7}{8}";

    fn project(nl: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n";
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        // R-1 and R-2 have titles of level 3, R-3 and the others none.
        let doc = (1..9).fold(DOC.to_string(), |doc, n| {
            let title = if n < 3 { "### " } else { "" };
            let item = format!(
                "<tyr-item id=\"7aa15014-0a1b-4c2d-8e3f-00000000000{n}\" type=\"req\" key=\"R-{n}\">\n\n{title}Item {n}\n\n</tyr-item>\n\n"
            );
            doc.replace(&format!("{{{n}}}"), &item)
        });
        std::fs::write(d.path().join("a.md"), doc.replace('\n', nl)).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    /// What the look at an edit and the edit itself say.
    fn said(nl: &str, args: &Value) -> Vec<String> {
        let (_d, mut ws) = project(nl);
        let mut args: document::EditDocArgs = serde_json::from_value(args.clone()).unwrap();
        args.file.get_or_insert("a.md".into());
        let look = (args.edits.is_empty() && args.move_section.is_none())
            .then(|| super::super::look(&ws, &args).unwrap().now_under);
        let r = document::run_edit_doc(&mut ws, &args).unwrap();
        if let Some(look) = look {
            assert_eq!(look, r.now_under, "{args:?}");
        }
        r.now_under.iter().map(|u| u.line(true)).collect()
    }

    /// <tyr-item id="45a34011-733f-4255-939d-a70aa406d2b0" type="unittest">
    /// An edit that adds a heading, takes one out or changes its level names the items and
    /// headings that stand under another one then, by that heading, in the same words as the
    /// look before it; not those whose title is at its level or above, nor those under a heading
    /// that stays. A new name for a heading, prose, and a heading above nothing name none. Of
    /// several edits what is back where it was is left out, and what a chapter's move says itself.
    /// <tyr-link type="verifies" target="63efdca5-6d3c-4560-a1c0-bd276907bd7f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_heading_takes_is_named() {
        let add = |text: &str, side: &str, at: &str| json!({"add": text, side: at});
        let replace = |old: &str, new: &str| json!({"replace": old, "with": new});
        let next_back = json!({"add": "## Next", "before": "R-4"});
        for (args, want) in [
            (
                add("## New", "after", "R-1"),
                &["R-2 and R-3 stand under New now"][..],
            ),
            (add("## New", "after", "R-2"), &["R-3 stands under New now"]),
            (
                add("## New", "before", "R-1"),
                &["R-1, R-2 and R-3 stand under New now"],
            ),
            // The title of R-2 ends it.
            (add("### New", "after", "R-1"), &[]),
            (
                add("### New", "before", "R-5"),
                &["R-5, R-6 and 2 more stand under New now"],
            ),
            // The chapter Sub is in another one, with its items.
            (
                add("## Mid", "before", "Sub"),
                &["Sub stands under Mid now"],
            ),
            (replace("## Next", ""), &["R-4 and Sub stand under Doc now"]),
            (replace("### Sub", "## Sub"), &["Sub stands under Doc now"]),
            (
                replace("# Doc", ""),
                &["R-1, R-2 and 2 more stand under no heading now"],
            ),
            (replace("## Next", "## Other"), &[]),
            (replace("## Next", "Next\n----"), &[]),
            (replace("## Next", "Words.\n\n## Next\n\nMore."), &[]),
            (replace("Intro.", "Other."), &[]),
            (add("## End", "after", "Next"), &[]),
            // A heading of the same call stood nowhere before.
            (
                json!({"edits": [
                    add("# New\n\n## Part", "after", "R-8"), replace("# New", "Words."),
                ]}),
                &[],
            ),
            // A second one of the same name.
            (
                add("### Sub", "after", "R-6"),
                &["R-7 and R-8 stand under Sub (in Next, line 45) now"],
            ),
            (json!({"edits": [replace("## Next", ""), next_back]}), &[]),
            (
                json!({"edits": [add("## New", "after", "R-1"), replace("## New", "## Newer")]}),
                &["R-2 and R-3 stand under Newer now"],
            ),
            (
                json!({"edits": [
                    add("## New", "after", "R-1"),
                    {"move": "Next", "before": "New"},
                    replace("### Sub", "### Part"),
                ]}),
                &["R-2 and R-3 stand under New now"],
            ),
            // `moves` says what the chapter takes.
            (
                json!({"edits": [
                    {"move": "Next", "after": "R-2"}, replace("## Next", "## Other"),
                    {"file": "a.md", "add": "## End", "after": "Other"},
                ]}),
                &[],
            ),
        ] {
            for nl in ["\n", "\r\n"] {
                assert_eq!(said(nl, &args), want, "{args}");
            }
        }
        let (_d, ws) = project("\n");
        let args = serde_json::from_value(json!({"file": "a.md", "add": "## New", "after": "R-2"}));
        let look = super::super::look(&ws, &args.unwrap()).unwrap();
        assert!(
            look.lines()
                .contains(&"R-3 would then stand under New".into())
        );
    }

    /// <tyr-item id="7e176607-9f78-4045-a71d-c8a2d2e80983" type="unittest">
    /// A new item written with a heading names what stands under that one besides it; without a
    /// heading, and at the end of a chapter, nothing.
    /// <tyr-link type="verifies" target="2b98ab2a-d824-4723-a091-42c35b78bd0b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_items_heading_names_what_it_takes() {
        for (place, heading, want) in [
            (
                "R-1",
                Some("## Mid"),
                &["R-2 and R-3 stand under Mid now"][..],
            ),
            ("R-3", Some("## Mid"), &[]),
            ("R-1", None, &[]),
        ] {
            let (_d, ws) = project("\n");
            let args = json!({"type": "req", "after": place, "title": "X", "heading": heading});
            let args: create::CreateArgs = serde_json::from_value(args).unwrap();
            let r = create::run(&ws, &args).unwrap();
            let said: Vec<String> = r.now_under.iter().map(|u| u.line(true)).collect();
            assert_eq!(said, want, "{place} {heading:?}");
        }
    }
}
