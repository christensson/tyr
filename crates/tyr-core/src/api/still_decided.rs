//! What a write leaves decided (`done:`, ADR 0063) though it changed what was decided: one line
//! in the answer of each write, in the same words for every front end. Nothing is set back.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{Workspace, command_word, flag_word};
use crate::decided::{self, Decided};
use crate::edit::Change;
use crate::model::Model;
use crate::scan::{Item, Link, RawFieldValue, canonical_id};
use crate::shell::Word;

/// How many items are named, and how many links of one type.
const NAMED: usize = 3;

/// The items that are decided as before, with another content.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct StillDecided {
    /// How many items.
    pub count: usize,
    /// The first 3, by key or short id.
    pub items: Vec<String>,
    /// The values by which they are decided, such as `agreed`.
    pub values: Vec<String>,
    /// What is another now: `text`, `type`, fields by name, and `link TYPE TARGET` for a link
    /// that is gone (`links TYPE` for more than 3 of a type).
    pub parts: Vec<String>,
    /// The command that sets the status back, of the first item where there are more than 3.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Word>,
}

/// [`StillDecided`] while the items of a write are looked at.
#[derive(Default)]
pub(crate) struct Looked {
    count: usize,
    items: Vec<String>,
    values: Vec<String>,
    parts: Vec<String>,
    /// The targets of the links gone, by type: at most one more than are named.
    links: BTreeMap<String, BTreeSet<String>>,
    /// The project the items are in, where the one opened is another: a command names it.
    project: Option<String>,
    /// What sets each item back; `None` once two items differ, or one has nothing.
    back: Option<Option<(String, String)>>,
}

fn add(all: &mut Vec<String>, one: &str) {
    if !all.iter().any(|a| a == one) {
        all.push(one.to_string());
    }
}

impl Looked {
    /// An item as it was in `ws` and as it is `after`, read by the model of `now`. `given`: the
    /// fields that the write names, which whoever wrote it decided.
    pub fn look(
        &mut self,
        (ws, before): (&Workspace, &Item),
        (now, after): (&Workspace, &Item),
        given: &[String],
    ) {
        let (was, is) = (&ws.project().model, &now.project().model);
        let mut still = decided::still((was, before), (is, after));
        still.retain(|d| !given.contains(&d.field.name));
        if still.is_empty() {
            return;
        }
        let parts = parts((was, before), (is, after));
        let gone = links_gone((ws, before), (now, after));
        if parts.is_empty() && gone.is_empty() {
            return;
        }
        self.count += 1;
        self.project = now.home_id().map(str::to_string);
        if self.items.len() < NAMED {
            (self.items).push(crate::graph::key_or_short(now.project(), after));
        }
        still.iter().for_each(|d| add(&mut self.values, d.value));
        parts.iter().for_each(|p| add(&mut self.parts, p));
        for l in gone {
            let to = self.links.entry(l.link_type.clone()).or_default();
            if to.len() <= NAMED {
                to.insert(target(ws, l));
            }
        }
        let back = still.iter().find_map(step);
        match &mut self.back {
            None => self.back = Some(back),
            Some(all) if *all != back => *all = None,
            Some(_) => {}
        }
    }

    pub fn told(self) -> Option<StillDecided> {
        let first = self.items.first()?;
        let named = match self.count > NAMED {
            true => command_word(first),
            false => {
                let all: Vec<Word> = self.items.iter().map(|i| command_word(i)).collect();
                Word::all(&all)
            }
        };
        let project = (self.project).map_or(Word::default(), |p| {
            crate::words!(" --project {}", command_word(&p))
        });
        let back = (self.back.flatten()).map(|(field, value)| {
            crate::words!("tyr set {} {}{}", named, flag_word(&field, &value), project)
        });
        let mut parts = self.parts;
        for (link_type, to) in self.links {
            match to.len() > NAMED {
                true => parts.push(format!("links {link_type}")),
                false => parts.extend(to.iter().map(|to| format!("link {link_type} {to}"))),
            }
        }
        Some(StillDecided {
            count: self.count,
            items: self.items,
            values: self.values,
            parts,
            back,
        })
    }
}

fn step(d: &Decided) -> Option<(String, String)> {
    decided::step_back(d.field).map(|v| (d.field.name.clone(), v.to_string()))
}

/// What differs of what an item is decided for ([`decided::parts`]), but for the level of its
/// headings, which a move changes: nobody agrees to that.
pub(super) fn parts(before: (&Model, &Item), after: (&Model, &Item)) -> Vec<String> {
    let mut parts = decided::parts(before, after);
    if parts.iter().any(|p| p == "text") && crate::review::same::only_laid_out(before.1, after.1) {
        parts.retain(|p| p != "text");
    }
    parts
}

/// The item a link leads to, as a command names it.
pub(super) fn target(ws: &Workspace, l: &Link) -> String {
    match super::link::leads_to(&ws.snapshot().world(), l) {
        Some(r) => ws.name_across(r),
        None => crate::scan::short_id(&l.target).to_string(),
    }
}

/// The links of `before` that `after` has no more, by type and by the item they lead to, however
/// it is written. Not one whose type the model has no more, where a new one leads there.
pub(super) fn links_gone<'a>(
    (ws, before): (&Workspace, &'a Item),
    (now, after): (&Workspace, &Item),
) -> Vec<&'a Link> {
    let written = |a: &Link, b: &Link| {
        a.link_type == b.link_type && a.project == b.project && a.target == b.target
    };
    let maybe: Vec<&Link> = (before.links.iter())
        .filter(|l| !after.links.iter().any(|o| written(o, l)))
        .collect();
    if maybe.is_empty() {
        return maybe;
    }
    let leads = |ws: &Workspace, l: &Link| -> (Option<String>, String) {
        let w = ws.snapshot().world();
        match super::link::leads_to(&w, l) {
            Some(r) => {
                let project = w.ids[r.project].filter(|_| !r.is_local());
                (project.map(str::to_string), w.item(r).id.clone())
            }
            None => {
                let own = ws.project().model.id.as_deref();
                let project = l.project.clone().filter(|p| own != Some(p));
                (project, canonical_id(&l.target))
            }
        }
    };
    let was: Vec<_> = before.links.iter().map(|l| leads(ws, l)).collect();
    let is: Vec<_> = after.links.iter().map(|l| leads(now, l)).collect();
    let mut gone: Vec<(&Link, (Option<String>, String))> = Vec::new();
    for l in maybe {
        let to = leads(ws, l);
        let there =
            |t: &str| (after.links.iter().zip(&is)).any(|(o, x)| o.link_type == t && *x == to);
        let renamed = || {
            !now.project().model.has_link(&l.link_type)
                && (after.links.iter().zip(&is)).any(|(o, x)| {
                    *x == to
                        && !(before.links.iter().zip(&was))
                            .any(|(b, y)| b.link_type == o.link_type && *y == to)
                })
        };
        let told = gone
            .iter()
            .any(|(g, x)| g.link_type == l.link_type && *x == to);
        if !told && !there(&l.link_type) && !renamed() {
            gone.push((l, to));
        }
    }
    gone.into_iter().map(|(l, _)| l).collect()
}

/// Of items written just now, as they were before; `ws` has read them again.
pub(crate) fn of<'a>(
    ws: &Workspace,
    was: impl IntoIterator<Item = &'a Item>,
    given: &[String],
) -> Option<StillDecided> {
    let mut all = Looked::default();
    for was in was {
        if let Ok(i) = ws.resolve(&was.id) {
            all.look((ws, was), (ws, ws.item(i)), given);
        }
    }
    all.told()
}

/// Of items whose tags get these `changes`, whether they are written yet or not. Counts no step
/// for an item that is not decided.
pub(crate) fn by_changes<'a>(
    ws: &Workspace,
    changes: impl IntoIterator<Item = (usize, &'a [Change])>,
) -> Option<StillDecided> {
    let mut all = Looked::default();
    for (i, changes) in changes {
        let it = ws.item(i);
        if it.obsolete || decided::values(&ws.project().model, it).is_empty() {
            continue;
        }
        let given: Vec<String> = (changes.iter())
            .filter_map(|c| match c {
                Change::Field { name, .. } => Some(name.clone()),
                _ => None,
            })
            .collect();
        all.look((ws, it), (ws, &with(it, changes)), &given);
    }
    all.told()
}

/// `it` with its fields of one line and its links as `changes` make them.
fn with(it: &Item, changes: &[Change]) -> Item {
    let mut it = it.clone();
    for c in changes {
        match c {
            Change::Field { name, value, .. } => set_field(&mut it, name, value.as_deref()),
            Change::Unlink {
                link_type,
                target,
                project,
            } => it.links.retain(|l| {
                link_type.as_ref().is_some_and(|t| *t != l.link_type)
                    || canonical_id(&l.target) != canonical_id(target)
                    || project.as_ref().is_some_and(|p| *p != l.project)
            }),
            Change::Retarget {
                link_type,
                target,
                project,
                to,
            } => {
                if let Some(l) = it.links.iter_mut().find(|l| {
                    l.link_type == *link_type
                        && canonical_id(&l.target) == canonical_id(target)
                        && l.project == *project
                }) {
                    l.link_type.clone_from(&to.link_type);
                    l.target.clone_from(&to.target);
                    l.project.clone_from(&to.project);
                }
            }
            Change::Link(_) | Change::Reviewed(_) | Change::Unreviewed(_) => {}
        }
    }
    it
}

/// Give `it` the field `name` with this value, or none.
fn set_field(it: &mut Item, name: &str, value: Option<&str>) {
    it.raw_fields.retain(|f| f.name != name);
    it.fields.remove(name);
    if let Some(value) = value {
        (it.fields).insert(name.to_string(), serde_json::Value::String(value.into()));
        it.raw_fields.push(RawFieldValue {
            name: name.to_string(),
            value: value.to_string(),
            line: 0,
            col: 0,
            node: false,
            unknown: Vec::new(),
        });
    }
}

/// `A`, `A and B`, `A, B and C`, with `and` or another word.
fn listed(all: &[String], word: &str) -> String {
    match all {
        [most @ .., last] if !most.is_empty() => format!("{} {word} {last}", most.join(", ")),
        _ => all.concat(),
    }
}

impl StillDecided {
    /// `R-4 stays agreed, now with another text`; `checked`: nothing is written yet.
    pub fn words(&self, checked: bool) -> String {
        let one = self.count == 1;
        // Of several items each has one of these, not all.
        let both = if one { "and" } else { "or" };
        let mut names = self.items.clone();
        if self.count > names.len() {
            names.push(format!("{} more", self.count - names.len()));
        }
        let stays = match (checked, one) {
            (true, _) => "would stay",
            (false, true) => "stays",
            (false, false) => "stay",
        };
        let gone = |p: &str| p.starts_with("link ") || p.starts_with("links ");
        let (links, parts): (Vec<String>, Vec<String>) =
            (self.parts.iter().cloned()).partition(|p| gone(p));
        let mut with = Vec::new();
        if !parts.is_empty() {
            with.push(format!("with another {}", listed(&parts, both)));
        }
        if !links.is_empty() {
            let its = if one { "its" } else { "their" };
            with.push(format!("without {its} {}", listed(&links, both)));
        }
        format!(
            "{} {stays} {}, {}{}",
            listed(&names, "and"),
            listed(&self.values, both),
            if checked { "" } else { "now " },
            with.join(&format!(" {both} "))
        )
    }

    /// [`StillDecided::words`] with the command that sets the status back, once it is written.
    pub fn said(&self, checked: bool) -> String {
        let words = self.words(checked);
        match self.back.as_ref().filter(|_| !checked) {
            Some(back) => {
                let them = match self.count {
                    1 => "it",
                    n if n > NAMED => "one",
                    _ => "them",
                };
                crate::hint!("{words} (`{}` sets {them} back)", back)
            }
            None => words,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::create::{CreateArgs, run_any};
    use super::super::edited::edited;
    use super::super::link::{LinkArgs, LinkOutput, UnlinkArgs, look_unlink, run_link, run_unlink};
    use super::super::reference::{self, RefArgs};
    use super::super::set::{self, SetArgs, SetOutput};
    use super::super::{Access, Workspace};
    use super::StillDecided;

    const MODEL: &str = concat!(
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: {type: enum, values: [draft, in_review, agreed, built], done: [agreed, built]}}\n",
        "      - {name: gate, type: {type: enum, values: [open, rejected, passed], done: [passed]}}\n",
        "      - {name: limit, type: float}\n",
        "      - {name: why, type: markdown}\n",
        "      - {name: owner, type: string, suspect: false}\n",
        "links:\n  - {name: refines, from: req, to: req, review: true}\n",
    );

    fn id(n: usize) -> String {
        format!("aaaaaaaa-0000-4000-8000-{n:012}")
    }

    /// `R-n` with these attributes, a heading and a text, linked to the items `to`.
    fn item(n: usize, attributes: &str, to: &[usize]) -> String {
        let links: String = (to.iter())
            .map(|t| {
                let to = id(*t);
                format!("<tyr-link type=\"refines\" target=\"{to}\"/>\n")
            })
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\"{attributes}>\n\n## Title {n}\n\nIt holds {n} l. It is red.\n\n{links}</tyr-item>\n\n",
            id(n)
        )
    }

    const AGREED: &str = " status=\"agreed\"";

    fn project(items: &str) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        std::fs::write(d.path().join("r.md"), format!("# All\n\n{items}")).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn said(still: Option<StillDecided>) -> String {
        still.map_or(String::new(), |s| s.said(false))
    }

    fn set(ws: &mut Workspace, items: &[&str], fields: &[&str], more: SetArgs) -> String {
        let args = SetArgs {
            items: items.iter().map(|s| s.to_string()).collect(),
            fields: fields.iter().map(|s| s.to_string()).collect(),
            ..more
        };
        let checked = args.check;
        let still = match set::run(ws, &args).unwrap() {
            SetOutput::One(r) => r.still,
            SetOutput::Many(r) => r.still,
        };
        still.map_or(String::new(), |s| s.said(checked))
    }

    fn text(text: &str) -> SetArgs {
        SetArgs {
            text: Some(text.into()),
            ..Default::default()
        }
    }

    /// <tyr-item id="0c8f1d0e-6d0b-4c1c-8a53-2b6e5f0e7a11" type="unittest">
    /// `set` of one item says that it stays decided when its text, title or a field that counts
    /// changed, and with `check` that it would; not for one that is not decided, obsolete or
    /// given its status in the same call, for a field left out of reviews, or for white space.
    /// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_changed_item_that_is_still_decided() {
        let items = item(1, AGREED, &[])
            + &item(2, " status=\"draft\"", &[])
            + &item(3, "", &[])
            + &item(4, " status=\"agreed\" obsolete=\"true\"", &[])
            + &item(5, " gate=\"passed\" limit=\"10\"", &[])
            + &item(6, " status=\"agreed\" gate=\"passed\"", &[]);
        let (_d, mut ws) = project(&items);
        let back = "(`tyr set R-1 status=in_review` sets it back)";
        let none = SetArgs::default;
        assert_eq!(
            set(&mut ws, &["R-1"], &[], text("It holds 2 l.")),
            format!("R-1 stays agreed, now with another text {back}")
        );
        let title = SetArgs {
            title: Some("New".into()),
            ..none()
        };
        assert_eq!(
            set(&mut ws, &["R-1"], &["limit=3"], title),
            format!("R-1 stays agreed, now with another text and limit {back}")
        );
        let long = set(&mut ws, &["R-1"], &["why=Since\n\nthen."], none());
        assert_eq!(
            long,
            format!("R-1 stays agreed, now with another why {back}")
        );
        for (fields, replace) in [(&["limit=7"][..], false), (&[], true)] {
            let args = SetArgs {
                check: true,
                replace: replace.then(|| "2 l".to_string()),
                with: replace.then(|| "3 l".to_string()),
                ..none()
            };
            let what = if replace { "text" } else { "limit" };
            assert_eq!(
                set(&mut ws, &["R-1"], fields, args),
                format!("R-1 would stay agreed, with another {what}")
            );
        }
        // No value before the first decided one but a refusal: no command.
        assert_eq!(
            set(&mut ws, &["R-5"], &["limit=3"], none()),
            "R-5 stays passed, now with another limit"
        );
        // By two fields: the one that has a way back.
        assert_eq!(
            set(&mut ws, &["R-6"], &["limit=3"], none()),
            "R-6 stays agreed and passed, now with another limit \
             (`tyr set R-6 status=in_review` sets it back)"
        );
        // One of them set by the call: of the other only.
        assert_eq!(
            set(&mut ws, &["R-6"], &["limit=4", "status=draft"], none()),
            "R-6 stays passed, now with another limit"
        );
        for (one, fields) in [
            ("R-1", &["limit=4", "status=agreed"][..]),
            ("R-1", &["limit=5", "status=built"]),
            ("R-1", &["limit=6", "status="]),
            ("R-2", &["limit=4"]),
            ("R-2", &["limit=5", "status=agreed"]),
            ("R-3", &["limit=4"]),
            ("R-4", &["limit=4"]),
            ("R-5", &["owner=Ada"]),
            ("R-5", &["limit=3.0"]),
        ] {
            assert_eq!(set(&mut ws, &[one], fields, none()), "", "{one} {fields:?}");
        }
        let wrapped = text("It holds 5 l.\nIt is\nred.");
        assert_eq!(set(&mut ws, &["R-5"], &[], wrapped), "");
    }

    /// <tyr-item id="1d4b2a77-0a2f-4f57-9a1e-90d1f2c6b3a2" type="unittest">
    /// Of several items a write says how many stay decided and names the first three, however
    /// many there are, with the command for all of up to three, else for the first, and none
    /// where they differ in what sets them back.
    /// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_items_that_are_still_decided() {
        let items = (1..=60)
            .map(|n| item(n, AGREED, if n > 1 { &[1] } else { &[] }))
            .chain([item(61, " gate=\"passed\"", &[]), item(62, "", &[1])])
            .collect::<String>();
        let (_d, mut ws) = project(&items);
        assert_eq!(
            set(
                &mut ws,
                &["R-1", "R-2", "R-62"],
                &["limit=3"],
                SetArgs::default()
            ),
            "R-1 and R-2 stay agreed, now with another limit \
             (`tyr set R-1 R-2 status=in_review` sets them back)"
        );
        assert_eq!(
            set(&mut ws, &["R-1", "R-61"], &["limit=4"], SetArgs::default()),
            "R-1 and R-61 stay agreed or passed, now with another limit"
        );
        // The same value again, and a status set for some.
        let both = ["limit=4", "status=agreed"];
        assert_eq!(set(&mut ws, &["R-1", "R-2"], &both, SetArgs::default()), "");
        let args = UnlinkArgs {
            query: Some("true".into()),
            to: vec!["R-1".into()],
            ..Default::default()
        };
        let looked = look_unlink(&ws, &args).unwrap().still;
        let LinkOutput::Many(r) = run_unlink(&mut ws, &args).unwrap() else {
            panic!("of many");
        };
        assert_eq!(looked, r.still);
        let still = r.still.unwrap();
        assert_eq!((still.count, still.items.len()), (59, 3));
        assert_eq!(still.parts, ["link refines R-1"]);
        assert_eq!(
            still.said(false),
            "R-2, R-3, R-4 and 56 more stay agreed, now without their link refines R-1 \
             (`tyr set R-2 status=in_review` sets one back)"
        );
    }

    /// <tyr-item id="2e5c3b88-1b30-4068-8b2f-a1e2a3d7c4b3" type="unittest">
    /// A link removed or pointed elsewhere is told of the item that had it, by its type and its
    /// target, and a new one is not; a reference written into an item, and a piece split off its
    /// text, are another text of it.
    /// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_and_splits_of_a_decided_item() {
        let items = item(1, AGREED, &[2, 3, 4, 5]) + &item(2, AGREED, &[]) + &item(3, AGREED, &[]);
        let items = items + &item(4, "", &[1]) + &item(5, "", &[]) + &item(6, AGREED, &[1]);
        let (_d, mut ws) = project(&items);
        let one = |r: LinkOutput| match r {
            LinkOutput::One(r) => said(r.still),
            LinkOutput::Many(r) => said(r.still),
        };
        let unlink = |to: &[&str]| UnlinkArgs {
            from: vec!["R-1".into()],
            to: to.iter().map(|t| t.to_string()).collect(),
            ..Default::default()
        };
        let link = |from: &str, to: &str, old: Option<&str>| LinkArgs {
            from: vec![from.into()],
            to: vec![to.into()],
            instead_of: old.map(str::to_string),
            ..Default::default()
        };
        let back = "(`tyr set R-1 status=in_review` sets it back)";
        assert!(
            look_unlink(&ws, &unlink(&["R-2", "R-3", "R-4", "R-5"]))
                .unwrap()
                .still
                .unwrap()
                .words(false)
                .ends_with("without its links refines")
        );
        assert_eq!(
            one(run_unlink(&mut ws, &unlink(&["R-2"])).unwrap()),
            format!("R-1 stays agreed, now without its link refines R-2 {back}")
        );
        assert_eq!(
            one(run_link(&mut ws, &link("R-1", "R-2", None)).unwrap()),
            ""
        );
        ws.refresh().unwrap();
        // One that leads there already stays; the other goes.
        for to in ["R-6", "R-2"] {
            let old = if to == "R-6" { "R-3" } else { "R-6" };
            assert_eq!(
                one(run_link(&mut ws, &link("R-1", to, Some(old))).unwrap()),
                format!("R-1 stays agreed, now without its link refines {old} {back}")
            );
            ws.refresh().unwrap();
        }
        assert_eq!(
            one(run_link(&mut ws, &link("R-4", "R-2", Some("R-1"))).unwrap()),
            ""
        );
        ws.refresh().unwrap();
        let r = RefArgs {
            from: "R-3".into(),
            to: vec!["R-2".into()],
            list: true,
            ..Default::default()
        };
        assert_eq!(
            reference::run(&mut ws, &r)
                .unwrap()
                .still
                .unwrap()
                .words(false),
            "R-3 stays agreed, now with another text"
        );
        let args: CreateArgs = serde_json::from_value(serde_json::json!({
            "like": "R-2", "prose": "It is red.", "title": "Red", "fields": ["key=R-20"],
        }))
        .unwrap();
        let super::super::create::CreateOutput::One(made) = run_any(&mut ws, &args).unwrap() else {
            panic!("one item");
        };
        let split = made.like.unwrap().split.unwrap();
        assert_eq!(
            split.still.unwrap().words(false),
            "R-2 stays agreed, now with another text"
        );
    }

    /// <tyr-item id="3f6d4c99-2c41-4179-9c30-b2f3b4e8d5c4" type="unittest">
    /// After the user's own editor the items that stay decided with another content are told as
    /// after any write, moved ones too; not one whose status was changed there, one that was only
    /// moved, or one whose id two items have: which is which is not known.
    /// <tyr-link type="verifies" target="8f21c465-cbdd-487b-8232-110aeaf456ef"></tyr-link>
    /// </tyr-item>
    #[test]
    fn decided_items_after_the_users_editor() {
        let items = |n: usize| item(n, AGREED, &[9]);
        let rest = item(9, "", &[]);
        let (d, ws) = project(&(items(1) + &items(2) + &items(3) + &items(4) + &rest));
        let now = |text: String| {
            std::fs::write(d.path().join("r.md"), format!("# All\n\n{text}")).unwrap();
            let now = Workspace::open(d.path(), Access::ReadWrite).unwrap();
            edited(&ws, &now).unwrap().still.map(|s| s.words(false))
        };
        let other = |n: usize| items(n).replace("red", "blue");
        // Moved below the others and reworded; only moved; its status set back; its heading one
        // level down.
        let set_back = other(3).replace("agreed", "in_review");
        let deeper = items(4).replace("## ", "### ");
        assert_eq!(
            now(items(2) + &set_back + &deeper + &rest + &other(1)).as_deref(),
            Some("R-1 stays agreed, now with another text")
        );
        assert_eq!(now(other(1) + &items(1) + &items(2) + &rest), None);
        let cut = item(1, AGREED, &[]);
        assert_eq!(
            now(cut + &other(2) + &rest).as_deref(),
            Some(
                "R-1 and R-2 stay agreed, now with another text or without their link refines R-9"
            )
        );
    }
}
