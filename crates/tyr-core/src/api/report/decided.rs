//! What became of the items decided at the base (`done:`, ADR 0063): decided as before with
//! another content, no longer decided, retired or gone. Each version is read by its own model.

use std::collections::{BTreeMap, BTreeSet};

use schemars::JsonSchema;
use serde::Serialize;

use super::{Named, is_zero, named};
use crate::api::Workspace;
use crate::api::history::pair;
use crate::api::scope::Scope;
use crate::api::still_decided::{self, links_gone, target};
use crate::decided::{self, Decided};
use crate::graph::ItemRef;
use crate::model::{FieldDef, FieldKind, Model};
use crate::review::same::Counted;
use crate::scan::Item;

/// What became of the items of one type that one field decided at the base.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DecidedThen {
    #[serde(rename = "type")]
    pub item_type: String,
    pub field: String,
    /// The values by which they were decided, such as `agreed`.
    pub values: Vec<String>,
    /// How many were decided at the base; the counts below, but for `newly`, add up to it.
    pub decided: usize,
    /// Decided by the same value, for the same content.
    pub same: usize,
    /// Decided by the same value, for another content.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub changed: usize,
    /// Decided by another value now.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub otherwise: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub no_longer: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub obsolete: usize,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub gone: usize,
    /// Not known: two items have the id in a version, or the model no longer says what decides.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub not_compared: usize,
    /// Decided since: not at the base, or not there yet.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub newly: usize,
    /// Their values, for text output.
    #[serde(skip)]
    pub newly_values: Vec<String>,
}

impl DecidedThen {
    /// Whether each item decided at the base is so still, for the same content.
    pub fn all_the_same(&self) -> bool {
        self.same == self.decided
    }

    /// `20 agreed; of these 12 the same, 7 changed and still agreed, 1 obsolete`.
    pub fn words(&self) -> String {
        let values = self.values.join(" or ");
        let mut parts = vec![format!("{} the same", self.same)];
        for (n, what) in [
            (self.changed, format!("changed and still {values}")),
            (self.otherwise, "decided by another value".to_string()),
            (self.no_longer, format!("no longer {values}")),
            (self.obsolete, "obsolete".to_string()),
            (self.gone, "gone".to_string()),
            (self.not_compared, "not compared".to_string()),
        ] {
            if n > 0 {
                parts.push(format!("{n} {what}"));
            }
        }
        let newly = match self.newly {
            0 => String::new(),
            n => format!(" · {n} newly {}", self.newly_values.join(" or ")),
        };
        format!(
            "{} {values}; of these {}{newly}",
            self.decided,
            parts.join(", ")
        )
    }
}

/// What became of an item that was decided at the base and is not the same.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum DecidedNow {
    /// Decided by the same value, for another content: nobody said so of this one.
    Changed,
    /// Decided by another value.
    Otherwise,
    NoLonger,
    Obsolete,
    Gone,
    /// Two items have its id in one of the versions, and their keys do not tell which is which.
    NotCompared,
}

/// An item decided at the base that is not the same now.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, JsonSchema)]
pub struct DecidedChanged {
    pub item: Named,
    pub field: String,
    pub became: DecidedNow,
    /// Its value at the base, and now when it has one.
    pub was: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub now: Option<String>,
    /// What changed: `text`, `type`, fields by name, `link TYPE TARGET` for a link that is gone.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<String>,
}

#[derive(Default)]
pub(super) struct Found {
    pub counts: Vec<DecidedThen>,
    pub changed: Vec<DecidedChanged>,
    pub notes: Vec<String>,
}

/// What an item of one version is in the other: an item there, none, or not known, where two
/// items have its id and their keys do not tell.
#[derive(Clone, Copy, PartialEq)]
enum Other {
    Is(usize),
    None,
    Unknown,
}

/// Each item of `base` with what it is in `head`, and the other way round.
fn paired(base: &Workspace, head: &Workspace) -> [Vec<Other>; 2] {
    let (then, now) = (base.project(), head.project());
    let mut out = [then, now].map(|p| vec![Other::Unknown; p.items.len()]);
    let (was, is) = (pair::places(then), pair::places(now));
    for id in (was.keys().chain(is.keys())).collect::<BTreeSet<_>>() {
        let of = |all: &BTreeMap<&str, Vec<usize>>| all.get(id).cloned().unwrap_or_default();
        let p = pair::pair_at((then, &of(&was)), (now, &of(&is)));
        if !p.sure {
            continue;
        }
        for (i, j) in p.both {
            (out[0][i], out[1][j]) = (Other::Is(j), Other::Is(i));
        }
        p.before.iter().for_each(|&i| out[0][i] = Other::None);
        p.now.iter().for_each(|&j| out[1][j] = Other::None);
    }
    out
}

/// The value of a field as written.
fn value<'a>(it: &'a Item, field: &str) -> Option<&'a str> {
    let f = it.raw_fields.iter().find(|f| f.name == field)?;
    Some(f.value.trim()).filter(|v| !v.is_empty())
}

/// What of an item changed that it was decided for: what either model counts, but for what only
/// the model calls otherwise, and the links that are gone.
fn parts((base, old): (&Workspace, &Item), (head, new): (&Workspace, &Item)) -> Vec<String> {
    let (then, now) = (&base.project().model, &head.project().model);
    let mut out = still_decided::parts((then, old), (now, new));
    if !out.is_empty() {
        let told = Counted::of(old).resolved(&base.snapshot().world(), 0).told(
            then,
            &Counted::of(new).resolved(&head.snapshot().world(), 0),
            now,
        );
        out.retain(|p| told.contains(p));
    }
    out.extend(
        (links_gone((base, old), (head, new)).into_iter())
            .map(|l| format!("link {} {}", l.link_type, target(base, l))),
    );
    out
}

/// The field of items of type `new` in the model `to` that is `field` of type `old` in `from`:
/// by its name, else the one field that `to` alone has there with a `done:`, where `from` alone
/// has the old one and no other: the model gave it another name.
fn field_in<'a>(
    (from, old, field): (&Model, &str, &str),
    (to, new): (&'a Model, &str),
) -> Option<&'a FieldDef> {
    let has = |m: &Model, t: &str, f: &str| m.item_type(t).is_some_and(|t| t.field(f).is_some());
    if has(to, new, field) {
        return decided::fields(to, new).find(|f| f.name == field);
    }
    let mut lost = decided::fields(from, old).filter(|f| !has(to, new, &f.name));
    if lost.next().is_none_or(|f| f.name != field) || lost.next().is_some() {
        return None;
    }
    let mut new_ones = decided::fields(to, new).filter(|f| !has(from, old, &f.name));
    let one = new_ones.next()?;
    new_ones.next().is_none().then_some(one)
}

/// Whether the value `was` of field `old` is called `is` in `new`: of their values each model
/// has one alone, these two, so that no other can be meant.
fn same_value((old, was): (&FieldDef, &str), (new, is): (&FieldDef, &str)) -> bool {
    let (FieldKind::Enum(a), FieldKind::Enum(b)) = (&old.kind, &new.kind) else {
        return was == is;
    };
    let alone = |of: &[String], other: &[String], v: &str| {
        let mut left = of.iter().filter(|x| !other.contains(x));
        left.next().is_some_and(|x| x == v) && left.next().is_none()
    };
    was == is || (alone(a, b, was) && alone(b, a, is))
}

/// Whether the change left the item's type as it was, but for a name that only the model changed.
fn same_type(old: &Item, new: &Item, now: &Model) -> bool {
    new.item_type == old.item_type || now.item_type(&old.item_type).is_none()
}

/// What became of the items of `base` in `scope` that were decided there. `rev`: its name.
pub(super) fn decided_then(head: &Workspace, base: &Workspace, rev: &str, scope: &Scope) -> Found {
    let (then, now) = (&base.project().model, &head.project().model);
    let [is, was] = paired(base, head);
    let mut counts: BTreeMap<(String, String), DecidedThen> = BTreeMap::new();
    let mut out = Found::default();
    // By type and field, the items of which the model alone says something else now.
    let mut by_model: BTreeMap<(String, String), BTreeSet<&str>> = BTreeMap::new();
    for (i, old) in base.project().items.iter().enumerate() {
        if old.obsolete || old.id.is_empty() {
            continue;
        }
        let decided = decided::values(then, old);
        if decided.is_empty() {
            continue;
        }
        let at = match is[i] {
            Other::Is(k) => Some(k),
            Other::None | Other::Unknown => None,
        };
        let new = at.map(|k| head.item(k));
        if !scope.contains(&old.file) && !new.is_some_and(|n| scope.contains(&n.file)) {
            continue;
        }
        let unknown = is[i] == Other::Unknown;
        let mut changed: Option<Vec<String>> = None;
        for Decided { field, value: v } in decided {
            let key = (old.item_type.clone(), field.name.clone());
            let c = (counts.entry(key.clone())).or_insert_with(|| DecidedThen {
                item_type: key.0.clone(),
                field: key.1.clone(),
                ..Default::default()
            });
            c.decided += 1;
            if !c.values.iter().any(|x| x == v) {
                c.values.push(v.to_string());
            }
            let mut parts = Vec::new();
            let mut name = &field.name;
            let became = match new {
                _ if unknown => DecidedNow::NotCompared,
                None => DecidedNow::Gone,
                Some(new) if new.obsolete => DecidedNow::Obsolete,
                Some(new) => {
                    let same_type = same_type(old, new, now);
                    let def = field_in((then, &old.item_type, &field.name), (now, &new.item_type));
                    name = def.map_or(&field.name, |f| &f.name);
                    // No one changed the item: the model has another rule.
                    if def.is_none() && same_type {
                        c.not_compared += 1;
                        by_model.entry(key).or_default().insert(&old.id);
                        continue;
                    }
                    parts.clone_from(
                        changed.get_or_insert_with(|| self::parts((base, old), (head, new))),
                    );
                    let stands = decided::values(now, new);
                    match stands.iter().find(|d| d.field.name == *name) {
                        Some(d) if !same_value((field, v), (d.field, d.value)) => {
                            DecidedNow::Otherwise
                        }
                        Some(_) if parts.is_empty() => {
                            c.same += 1;
                            continue;
                        }
                        Some(_) => DecidedNow::Changed,
                        None => {
                            if same_type && value(new, name) == Some(v) {
                                by_model.entry(key).or_default().insert(&old.id);
                            }
                            DecidedNow::NoLonger
                        }
                    }
                }
            };
            *match became {
                DecidedNow::Changed => &mut c.changed,
                DecidedNow::Otherwise => &mut c.otherwise,
                DecidedNow::NoLonger => &mut c.no_longer,
                DecidedNow::Obsolete => &mut c.obsolete,
                DecidedNow::Gone => &mut c.gone,
                DecidedNow::NotCompared => &mut c.not_compared,
            } += 1;
            out.changed.push(DecidedChanged {
                item: match at {
                    Some(k) => named(head, ItemRef::local(k)),
                    None => named(base, ItemRef::local(i)),
                },
                field: field.name.clone(),
                became,
                was: v.to_string(),
                now: new
                    .filter(|_| !matches!(became, DecidedNow::NotCompared))
                    .and_then(|n| value(n, name))
                    .map(str::to_string),
                parts,
            });
        }
    }
    for (it, was) in head.project().items.iter().zip(was) {
        let old = match was {
            // Without an id, or with one of two items: not known.
            Other::Unknown => continue,
            Other::Is(k) => Some(base.item(k)),
            Other::None => None,
        };
        if it.obsolete || !scope.contains(&it.file) {
            continue;
        }
        for d in decided::values(now, it) {
            // What it was called at the base.
            let name = old
                .and_then(|o| field_in((now, &it.item_type, &d.field.name), (then, &o.item_type)))
                .map_or(&d.field.name, |f| &f.name);
            let before = old.and_then(|o| value(o, name));
            let decided_then = old.is_some_and(|o| {
                let was = decided::values(then, o);
                was.iter().any(|x| x.field.name == *name)
            });
            if decided_then {
                continue;
            }
            let key = (it.item_type.clone(), d.field.name.clone());
            if before == Some(d.value) && old.is_some_and(|o| same_type(o, it, now)) {
                // Put in force again, or decided by what the model says now: nobody did it.
                if !old.is_some_and(|o| o.obsolete) {
                    by_model.entry(key).or_default().insert(&it.id);
                }
                continue;
            }
            let c = (counts.entry(key.clone())).or_insert_with(|| DecidedThen {
                item_type: key.0,
                field: key.1,
                ..Default::default()
            });
            c.newly += 1;
            if !c.newly_values.iter().any(|v| v == d.value) {
                c.newly_values.push(d.value.to_string());
            }
        }
    }
    for ((item_type, field), ids) in by_model {
        let items = match ids.len() {
            1 => "1 item".to_string(),
            n => format!("{n} items"),
        };
        out.notes.push(format!(
            "`done:` of {item_type} {field} is not as it was at {rev}: for {items} the model, not \
             a change of the item, says otherwise whether it is decided"
        ));
    }
    out.counts = counts.into_values().collect();
    out.changed.sort_by(|a, b| {
        (a.became, &a.item.name, &a.field).cmp(&(b.became, &b.item.name, &b.field))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::super::{ReportArgs, ReportResult, report};
    use super::*;
    use crate::api::Access;
    use crate::vcs::testing::{git, has_git};

    const MODEL: &str = concat!(
        "vcs: git\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "      - {name: status, type: {type: enum, values: [draft, agreed, built], done: [agreed, built]}}\n",
        "      - {name: limit, type: float}\n",
        "links:\n  - {name: refines, from: req, to: req}\n",
    );

    struct Project(tempfile::TempDir);

    impl Project {
        fn new(items: &str) -> Option<Project> {
            if !has_git() {
                return None;
            }
            let p = Project(tempfile::tempdir().unwrap());
            p.write("tyr-model.yaml", MODEL);
            p.write("r.md", items);
            git(p.0.path(), &["init", "-q"]);
            git(p.0.path(), &["add", "-A"]);
            git(p.0.path(), &["commit", "-qm", "base"]);
            Some(p)
        }

        fn write(&self, file: &str, text: &str) {
            std::fs::write(self.0.path().join(file), text).unwrap();
        }

        fn report(&self) -> ReportResult {
            let ws = Workspace::open(self.0.path(), Access::ReadOnly).unwrap();
            let args = ReportArgs {
                base: Some("HEAD".into()),
                ..Default::default()
            };
            report(&ws, &args).unwrap()
        }

        /// The words of the verdict, the rows, and the notes about `done:`.
        fn said(&self) -> (Vec<String>, Vec<String>, Vec<String>) {
            let r = self.report();
            let counts = r.verdict.unwrap().change.unwrap().decided;
            for c in &counts {
                let parts = [
                    c.same,
                    c.changed,
                    c.otherwise,
                    c.no_longer,
                    c.obsolete,
                    c.gone,
                ];
                assert_eq!(
                    c.decided,
                    parts.iter().sum::<usize>() + c.not_compared,
                    "{c:?}"
                );
            }
            let rows = r.decided_changed.map_or(Vec::new(), |r| r.rows);
            let row = |d: &DecidedChanged| {
                let now = d.now.as_deref().unwrap_or("-");
                let parts = d.parts.join(", ");
                format!("{} {:?} {}>{now} {parts}", d.item.name, d.became, d.was)
                    .trim_end()
                    .to_string()
            };
            (
                counts.iter().map(DecidedThen::words).collect(),
                rows.iter().map(row).collect(),
                r.notes
                    .into_iter()
                    .filter(|n| n.contains("`done:`"))
                    .collect(),
            )
        }
    }

    fn id(n: usize) -> String {
        format!("aaaaaaaa-0000-4000-8000-{n:012}")
    }

    fn item(n: usize, attributes: &str, text: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\"{attributes}>\n\n## R {n}\n\n{text}\n</tyr-item>\n\n",
            id(n)
        )
    }

    const AGREED: &str = " status=\"agreed\"";

    fn link(n: &str) -> String {
        format!("It is.\n<tyr-link type=\"refines\" target=\"{n}\"/>")
    }

    /// <tyr-item id="4a7e5daa-3d52-428a-8d41-c3a4c5f9e6d5" type="unittest">
    /// A report of a change tells each item decided at the base as the same, changed and still
    /// decided, decided by another value, no longer decided, obsolete or gone, wherever it stands
    /// now; two items with one id, in either version, are told apart by their keys; where these do
    /// not tell, they are not compared, and never told as the same.
    /// <tyr-link type="verifies" target="2a8fb65d-30d0-4481-a5cb-84d32872994f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_became_of_the_items_decided() {
        let base = item(1, AGREED, "It is.")
            + &item(2, AGREED, "It is.")
            + &item(3, AGREED, "It is.")
            + &item(4, AGREED, "It is.")
            + &item(5, AGREED, "It is.")
            + &item(6, AGREED, &link(&id(1)))
            + &item(7, " status=\"agreed\" obsolete=\"true\"", "It is.")
            + &item(8, " status=\"draft\"", "It is.");
        let Some(p) = Project::new(&base) else { return };
        let all = |same: usize| vec![format!("6 agreed; of these {same} the same")];
        assert_eq!(p.said(), (all(6), vec![], vec![]));
        // Moved to another file, a level deeper, wrapped, the link by its key: the same.
        p.write("r.md", "# All\n");
        let moved = base
            .replace("## R", "### R")
            .replace(&link(&id(1)), &link("R-1"));
        p.write("moved.md", &moved.replace("It is.\n", "It\nis.\n"));
        assert_eq!(p.said(), (all(6), vec![], vec![]));
        p.write("moved.md", "# Moved\n");
        // Each other fate; R-7 is in force again, which nobody agreed to now.
        let built = " status=\"built\"";
        let now = item(1, AGREED, "It was.")
            + &item(2, built, "It is.")
            + &item(3, " status=\"agreed\" obsolete=\"true\"", "It was.")
            + &item(4, "", "It is.")
            + &item(6, AGREED, &link(&id(2)))
            + &item(7, AGREED, "It is.")
            + &item(8, built, "It is.")
            + &item(9, AGREED, "It is.");
        p.write("r.md", &now);
        let (counts, rows, notes) = p.said();
        assert_eq!(
            counts,
            [
                "6 agreed; of these 0 the same, 2 changed and still agreed, 1 decided by another \
              value, 1 no longer agreed, 1 obsolete, 1 gone · 2 newly built or agreed"
            ]
        );
        assert_eq!(
            rows,
            [
                "R-1 Changed agreed>agreed text",
                "R-6 Changed agreed>agreed link refines R-1",
                "R-2 Otherwise agreed>built",
                "R-4 NoLonger agreed>-",
                "R-3 Obsolete agreed>agreed",
                "R-5 Gone agreed>-",
            ]
        );
        assert!(notes.is_empty(), "{notes:?}");
        // A copy with the same id, before or after the one that was there.
        let copy = item(1, AGREED, "It was.");
        for now in [copy.clone() + &base, base.clone() + &copy] {
            p.write("r.md", &now);
            let (counts, rows, _) = p.said();
            assert_eq!(counts, ["6 agreed; of these 5 the same, 1 not compared"]);
            assert_eq!(rows, ["R-1 NotCompared agreed>-"]);
        }
        // Two with it at the base, one of them now.
        let Some(p) = Project::new(&(item(1, AGREED, "It is.") + &copy)) else {
            return;
        };
        p.write("r.md", &item(1, AGREED, "It is."));
        let (counts, rows, _) = p.said();
        assert_eq!(counts, ["2 agreed; of these 0 the same, 2 not compared"]);
        assert_eq!(rows.len(), 2);
        // With a key each, the keys tell which one is gone.
        let other = item(2, AGREED, "It is.").replace(&id(2), &id(1));
        let Some(p) = Project::new(&(item(1, AGREED, "It is.") + &other)) else {
            return;
        };
        p.write("r.md", &item(1, AGREED, "It is."));
        let (counts, rows, _) = p.said();
        assert_eq!(counts, ["2 agreed; of these 1 the same, 1 gone"]);
        assert_eq!(rows, ["R-2 Gone agreed>-"]);
    }

    /// <tyr-item id="5b8f6ebb-4e63-4f9b-9e52-d4b5d6a0f7e6" type="unittest">
    /// Where the model alone makes an item decided or not, the report of a change says so in a
    /// note, compares nothing that the head's model no longer calls decided, and counts no item
    /// as decided since; a type or field that only the model renamed is no change.
    /// <tyr-link type="verifies" target="2a8fb65d-30d0-4481-a5cb-84d32872994f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_model_that_changed_what_is_decided() {
        let built = " status=\"built\" limit=\"1\"";
        let base = item(1, AGREED, "It is.")
            + &item(2, built, "It is.")
            + &item(3, " status=\"draft\"", "It is.");
        let Some(p) = Project::new(&base) else { return };
        let done = |to: &str| {
            p.write(
                "tyr-model.yaml",
                &MODEL.replace(", done: [agreed, built]", to),
            )
        };
        let note = |n: &str| {
            vec![format!(
                "`done:` of req status is not as it was at HEAD: for {n} the model, not a change \
                 of the item, says otherwise whether it is decided"
            )]
        };
        done(", done: [built]");
        assert_eq!(
            p.said(),
            (
                vec!["2 agreed or built; of these 1 the same, 1 no longer agreed or built".into()],
                vec!["R-1 NoLonger agreed>agreed".into()],
                note("1 item")
            )
        );
        done(", done: [draft, agreed, built]");
        assert_eq!(
            p.said(),
            (
                vec!["2 agreed or built; of these 2 the same".into()],
                vec![],
                note("1 item")
            )
        );
        done("");
        assert_eq!(
            p.said(),
            (
                vec!["2 agreed or built; of these 0 the same, 2 not compared".into()],
                vec![],
                note("2 items")
            )
        );
        // Another type given to an item, one that no value decides: the item's change.
        let note = "  - name: note\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: status, type: {type: enum, values: [draft, agreed, built]}}\nlinks:";
        let two = MODEL.replace("links:", note);
        let as_note = |t: &str| t.replacen("type=\"req\"", "type=\"note\"", 1);
        for there in [true, false] {
            let (from, to) = match there {
                true => (base.clone(), as_note(&base)),
                false => (as_note(&base), base.clone()),
            };
            let Some(q) = Project::new(&from) else { return };
            q.write("tyr-model.yaml", &two);
            git(q.0.path(), &["commit", "-qam", "two types"]);
            q.write("r.md", &to);
            let (counts, rows, notes) = q.said();
            assert!(notes.is_empty(), "{notes:?}");
            match there {
                true => assert_eq!(rows, ["R-1 NoLonger agreed>agreed type"]),
                false => assert_eq!(counts, ["1 built; of these 1 the same · 1 newly agreed"]),
            }
        }
        // The names of the field and of a value, with the items.
        let renamed = |t: &str| t.replace("status", "state").replace("agreed", "accepted");
        p.write("tyr-model.yaml", &renamed(MODEL));
        p.write("r.md", &renamed(&base));
        assert_eq!(
            p.said(),
            (
                vec!["2 agreed or built; of these 2 the same".into()],
                vec![],
                vec![]
            )
        );
        // Two values renamed: which is which is not known, and none is told as the same.
        let two = |t: &str| t.replace("agreed", "accepted").replace("built", "shipped");
        p.write("tyr-model.yaml", &two(MODEL));
        p.write("r.md", &two(&base));
        let (counts, rows, _) = p.said();
        assert_eq!(rows.len(), 2, "{counts:?} {rows:?}");
        // Names that the model changed, and the items with it.
        p.write(
            "tyr-model.yaml",
            &MODEL
                .replace("name: req", "name: need")
                .replace("req", "need")
                .replace("limit", "most"),
        );
        p.write(
            "r.md",
            &base
                .replace("type=\"req\"", "type=\"need\"")
                .replace("limit", "most"),
        );
        assert_eq!(
            p.said(),
            (
                vec!["2 agreed or built; of these 2 the same".into()],
                vec![],
                vec![]
            )
        );
    }
}
