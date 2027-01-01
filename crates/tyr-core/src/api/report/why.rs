//! What each review that a change recorded followed: whether the target changed, the item the
//! link is written in, both, or the link is new (`tyr report --base`, SW-REP-14). Told from the
//! two versions compared and the fingerprints of the link in each: that the target changed
//! before the review is certain, since the review records what it was; a change of the item can
//! be older or newer.

use std::collections::{BTreeSet, HashMap};

use schemars::JsonSchema;
use serde::Serialize;

use crate::api::Workspace;
use crate::api::diff::is_marked;
use crate::api::scope::Scope;
use crate::graph::{ItemRef, is_local, key_or_short};
use crate::refs::without_contents;
use crate::review::matches;
use crate::review::same::{Counted, Then, parts_changed};
use crate::scan::{Item, Link, canonical_id, short_id};

/// A link by the ids of its item, its type and its target.
pub(super) type LinkId = (String, String, String);

/// A link whose review was written by the change.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct ReviewDone {
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// At the base: `suspect`, `unreviewed`, `reviewed` (reviewed again) or `new` (no such
    /// link).
    pub was: String,
    pub after: ReviewAfter,
    /// The same in words, with what changed: `SW-1 changed (text), T-1 did not`.
    pub why: String,
}

/// What a review followed.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReviewAfter {
    /// The target changed since the base, and the item the link is written in did not.
    TargetChanged,
    /// Both changed since the base; the item may have changed after the review.
    BothChanged,
    /// The target changed before the base: the link was suspect there.
    ChangedBefore,
    /// Neither changed: the model counts other fields in a review.
    ModelChanged,
    /// The base has no such link.
    NewLink,
    /// The link had another type at the base, and the review it has now: nobody reviewed it anew.
    TypeChanged,
    /// The link had no review recorded.
    FirstReview,
    /// The target is not as the review recorded it: the link is suspect.
    SuspectAgain,
    /// The review the base had, written in tyr's present form.
    SameReview,
    /// A version that is needed for it is not known.
    NotKnown,
}

impl ReviewAfter {
    /// How many reviews followed it, for the report's first lines.
    pub fn count(self, n: usize) -> String {
        let one = |one: &str, many: &str| format!("{n} {}", if n == 1 { one } else { many });
        match self {
            ReviewAfter::TargetChanged => format!("{n} after a change of the target alone"),
            ReviewAfter::BothChanged => format!("{n} where both items changed"),
            ReviewAfter::ChangedBefore => {
                format!("{n} after a change of the target before the base")
            }
            ReviewAfter::ModelChanged => format!("{n} after a change of the model"),
            ReviewAfter::NewLink => one("of a new link", "of new links"),
            ReviewAfter::TypeChanged => {
                one("of a link of another type", "of links of another type") + " at the base"
            }
            ReviewAfter::FirstReview => one(
                "of a link without a review at the base",
                "of links without a review at the base",
            ),
            ReviewAfter::SuspectAgain => one("of a link suspect again", "of links suspect again"),
            ReviewAfter::SameReview => format!("{n} only written in another form"),
            ReviewAfter::NotKnown => format!("{n} after what is not known"),
        }
    }
}

/// A link whose review the base had and the change left, though the item it is written in is not
/// as it was. The review stands.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, JsonSchema)]
pub struct ReviewKept {
    pub item: String,
    #[serde(rename = "type")]
    pub link_type: String,
    pub target: String,
    /// What of the item changed since the base, of what counts in a review: `type`, `text`, names
    /// of fields.
    pub changed: Vec<String>,
}

impl ReviewKept {
    /// `SW-7 → SYS-12 (text)`.
    pub fn words(&self) -> String {
        let parts = self.changed.join(", ");
        format!("{} → {} ({parts})", self.item, self.target)
    }
}

/// What a change did to the reviews.
#[derive(Default)]
pub(super) struct Reviews {
    pub done: Vec<ReviewDone>,
    pub kept: Vec<ReviewKept>,
}

/// The parts of the item a link is written in that differ between two versions, but for the
/// reviews its links record.
fn parts_of(old: &Item, new: &Item) -> Vec<String> {
    let mut out = Vec::new();
    if old.item_type != new.item_type {
        out.push("type".to_string());
    }
    if without_contents(&old.data) != without_contents(&new.data) {
        out.push("text".to_string());
    }
    let fields = |it: &Item| -> Vec<(String, String)> {
        (it.raw_fields.iter())
            .map(|f| (f.name.clone(), f.value.clone()))
            .collect()
    };
    let (was, is) = (fields(old), fields(new));
    let differ: BTreeSet<&String> = (was.iter().filter(|f| !is.contains(f)))
        .chain(is.iter().filter(|f| !was.contains(f)))
        .map(|(name, _)| name)
        .collect();
    out.extend(differ.into_iter().cloned());
    let links = |it: &Item| -> BTreeSet<(String, String, String)> {
        (it.links.iter())
            .map(|l| {
                let project = l.project.clone().unwrap_or_default();
                (l.link_type.clone(), project, canonical_id(&l.target))
            })
            .collect()
    };
    if links(old) != links(new) {
        out.push("links".to_string());
    }
    if old.obsolete != new.obsolete {
        out.push("obsolete".to_string());
    }
    out
}

/// The versions compared.
struct Both<'a> {
    head: &'a Workspace,
    base: &'a Workspace,
    /// The projects of which one of the versions is not known.
    unknown: &'a BTreeSet<String>,
}

/// The target of a link in the two versions.
struct Target<'a> {
    now: &'a Item,
    model: &'a crate::model::Model,
    then: Option<(&'a Item, &'a crate::model::Model)>,
}

/// The links of reviewed types whose review the change wrote: a fingerprint at the head
/// that the base's link did not have, with the link's state at the base and what it followed. And
/// those whose review it left, of an item that it changed.
pub(super) fn reviews(
    head: &Workspace,
    base: &Workspace,
    base_open: &HashMap<LinkId, String>,
    unknown: &BTreeSet<String>,
    scope: &Scope,
) -> Reviews {
    let project = head.project();
    let reviewed = project.model.reviewed_types();
    let mut out = Reviews::default();
    if reviewed.is_empty() {
        return out;
    }
    let both = Both {
        head,
        base,
        unknown,
    };
    for (i, it) in project.items.iter().enumerate() {
        if !scope.contains(&it.file) || !it.links.iter().any(is_marked) {
            continue;
        }
        let own = !it.id.is_empty() && head.graph().shared_id(&project.items, i).is_none();
        let old = own
            .then(|| base.graph().by_id.get(&it.id))
            .flatten()
            .map(|&k| base.item(k));
        // What of the item changed, asked once for all its links.
        let mut changed: Option<Vec<String>> = None;
        for l in &it.links {
            if !is_marked(l) || !reviewed.contains(&l.link_type.as_str()) {
                continue;
            }
            let before = old.map_or(Vec::new(), |old| both.before(old, l));
            let target = canonical_id(&l.target);
            let there = (l.project.as_deref()).filter(|_| !is_local(project, l));
            // The state of `b`, a link of the base, there.
            let open = |b: &Link| {
                let id = (
                    it.id.clone(),
                    b.link_type.clone(),
                    format!("{}:{}", b.project.as_deref().unwrap_or(""), target),
                );
                base_open.get(&id).cloned()
            };
            if let Some(b) = before.iter().find(|b| b.reviewed == l.reviewed) {
                let Some(old) = old.filter(|_| !it.obsolete) else {
                    continue;
                };
                let changed = changed.get_or_insert_with(|| both.told(old, it));
                if !changed.is_empty() && open(b).is_none() && both.stands(l) {
                    out.kept.push(ReviewKept {
                        item: key_or_short(project, it),
                        link_type: l.link_type.clone(),
                        target: both.name(there, &target),
                        changed: changed.clone(),
                    });
                }
                continue;
            }
            let other = old
                .filter(|_| before.is_empty())
                .and_then(|old| both.of_another_type(old, it, l));
            // Of two links to one target, the one that was reviewed.
            let before = (before.iter().find(|b| is_marked(b))).or(before.first());
            let was = match before.copied().or(other) {
                None => "new".to_string(),
                Some(b) => open(b).unwrap_or_else(|| "reviewed".to_string()),
            };
            let item = key_or_short(project, it);
            let name = both.name(there, &target);
            let (after, why) = match (own, other) {
                (true, Some(b)) if !both.is_suspect(l) => {
                    let mut why = format!("the link was {}; its review was of that", b.link_type);
                    let told = old.map_or(Vec::new(), |old| both.told(old, it));
                    if !told.is_empty() {
                        why += &format!("; {item} changed since ({})", told.join(", "));
                    }
                    (ReviewAfter::TypeChanged, why)
                }
                (true, _) => both.why((&item, it), (&name, l), old, before.copied()),
                (false, _) => (
                    ReviewAfter::NotKnown,
                    format!("not known: {item} has no id of its own"),
                ),
            };
            out.done.push(ReviewDone {
                item,
                link_type: l.link_type.clone(),
                target: name,
                was,
                after,
                why,
            });
        }
    }
    out.done.sort();
    out.kept.sort();
    out
}

impl<'a> Both<'a> {
    /// Whether the target of `l` is as its review recorded it.
    fn stands(&self, l: &Link) -> bool {
        let recorded = l.reviewed.as_deref().unwrap_or_default();
        (self.target(l)).is_ok_and(|t| !t.now.obsolete && matches(t.model, recorded, t.now))
    }

    /// Whether the target of `l` is known, and not as its review recorded it.
    fn is_suspect(&self, l: &Link) -> bool {
        let recorded = l.reviewed.as_deref().unwrap_or_default();
        (self.target(l)).is_ok_and(|t| !matches(t.model, recorded, t.now))
    }

    /// What to tell of `it`, which was `old` at the base, of what counts in a review.
    fn told(&self, old: &Item, it: &Item) -> Vec<String> {
        let (w, then) = (self.head.snapshot().world(), self.base.snapshot().world());
        Counted::of(old).resolved(&then, 0).told(
            &self.base.project().model,
            &Counted::of(it).resolved(&w, 0),
            &self.head.project().model,
        )
    }

    /// Where a link leads: its project, when that is another one than that of `w`, and the id.
    fn leads(w: &Workspace, l: &Link) -> (Option<String>, String) {
        let there = l.project.clone().filter(|_| !is_local(w.project(), l));
        (there, canonical_id(&l.target))
    }

    /// The link of `old`, the item at the base, that `l` of `it` was there, when its type is
    /// another one since and its review the same. Not one that `it` has beside `l`.
    fn of_another_type(&self, old: &'a Item, it: &Item, l: &Link) -> Option<&'a Link> {
        let to = Self::leads(self.head, l);
        let reviewed = self.base.project().model.reviewed_types();
        (old.links.iter()).find(|b| {
            b.reviewed == l.reviewed
                && reviewed.contains(&b.link_type.as_str())
                && Self::leads(self.base, b) == to
                && !(it.links.iter())
                    .any(|o| o.link_type == b.link_type && Self::leads(self.head, o) == to)
        })
    }

    /// The links of `old`, the item at the base, that `l` was there: to the same target, of
    /// the same type, or of one that the model does not have any more.
    fn before(&self, old: &'a Item, l: &Link) -> Vec<&'a Link> {
        let target = Self::leads(self.head, l);
        let to_it: Vec<&Link> = (old.links.iter())
            .filter(|b| Self::leads(self.base, b) == target)
            .collect();
        let same: Vec<&Link> = (to_it.iter().copied())
            .filter(|b| b.link_type == l.link_type)
            .collect();
        let types = &self.head.project().model.links;
        match same.is_empty() {
            true => (to_it.into_iter())
                .filter(|b| types.iter().all(|t| t.name != b.link_type))
                .collect(),
            false => same,
        }
    }

    /// The target `id` by its key, with its project for one of another, `there`.
    fn name(&self, there: Option<&str>, id: &str) -> String {
        let own = self.head.project();
        let snap = self.head.snapshot();
        match there {
            // By its key there, when its project is loaded.
            Some(p) => {
                let key = (snap.external(p).and_then(|e| e.loaded())).and_then(|e| {
                    let i = e.graph.first_with_id(&e.project.items, id)?;
                    Some(key_or_short(&e.project, &e.project.items[i]))
                });
                format!("{p}:{}", key.unwrap_or_else(|| short_id(id).to_string()))
            }
            None => match self.head.graph().first_with_id(&own.items, id) {
                Some(k) => key_or_short(own, self.head.item(k)),
                None => short_id(id).to_string(),
            },
        }
    }

    /// The target of `l`, or why it is not known.
    fn target(&self, l: &Link) -> Result<Target<'a>, String> {
        let there = (l.project.as_deref()).filter(|_| !is_local(self.head.project(), l));
        let id = canonical_id(&l.target);
        let find = |ws: &'a Workspace| {
            let w = ws.snapshot().world();
            let k = there.map_or(Some(0), |p| w.index_of(p))?;
            let m = w.member(k)?;
            let i = *m.graph.by_id.get(&id)?;
            let own = m.graph.shared_id(&m.project.items, i).is_none();
            own.then(|| {
                let r = ItemRef {
                    project: k,
                    item: i,
                };
                (w.item(r), &m.project.model)
            })
        };
        let Some((now, model)) = find(self.head) else {
            let away = there.filter(|p| {
                let e = self.head.snapshot().external(p);
                e.is_none_or(|e| e.loaded().is_none())
            });
            return Err(match away {
                Some(p) => format!("project '{p}' is not available"),
                None => "the target is not found, or another item has its id".to_string(),
            });
        };
        let then = match there.is_some_and(|p| self.unknown.contains(p)) {
            true => None,
            false => find(self.base),
        };
        Ok(Target { now, model, then })
    }

    /// What the review that `l` of item `it` records followed, and that in words. `old` is the
    /// item at the base, `before` the link there.
    fn why(
        &self,
        (item, it): (&str, &Item),
        (target, l): (&str, &Link),
        old: Option<&Item>,
        before: Option<&Link>,
    ) -> (ReviewAfter, String) {
        let recorded = l.reviewed.as_deref().unwrap_or_default();
        let known = self.target(l);
        if let Ok(t) = &known
            && !matches(t.model, recorded, t.now)
        {
            let why = format!("the link is suspect: {target} is not as this review recorded it");
            return (ReviewAfter::SuspectAgain, why);
        }
        let Some(old) = old else {
            return (ReviewAfter::NewLink, format!("{item} is new"));
        };
        let Some(before) = before else {
            return (ReviewAfter::NewLink, "the link is new".to_string());
        };
        let t = match known {
            Ok(t) => t,
            Err(why) => return (ReviewAfter::NotKnown, format!("not known: {why}")),
        };
        let mine = parts_of(old, it);
        let of = |name: &str, parts: &[String]| format!("{name} changed ({})", parts.join(", "));
        let its = (t.then).map(|(then, model)| {
            let then = Then {
                item: then,
                model,
                recorded,
            };
            parts_changed(&then, t.model, t.now)
        });
        let both = |its: &[String]| {
            format!(
                "both changed: {target} ({}), {item} ({})",
                its.join(", "),
                mine.join(", ")
            )
        };
        let Some(mark) = before.reviewed.as_deref().filter(|_| is_marked(before)) else {
            let none = "no review recorded at the base";
            let why = match its.as_deref().unwrap_or_default() {
                [] if mine.is_empty() => none.to_string(),
                [] => format!("{none}; {}", of(item, &mine)),
                its if mine.is_empty() => format!("{none}; {}", of(target, its)),
                its => format!("{none}; {}", both(its)),
            };
            return (ReviewAfter::FirstReview, why);
        };
        if matches(t.model, mark, t.now) {
            let why = "the same review, only written in another form".to_string();
            return (ReviewAfter::SameReview, why);
        }
        let Some((then, model)) = t.then else {
            let why = format!(
                "{target} changed since the review before, whether before the base is not known"
            );
            return (ReviewAfter::NotKnown, why);
        };
        let its = its.unwrap_or_default();
        match (its.is_empty(), mine.is_empty()) {
            (false, true) => {
                let why = format!("{}, {item} did not", of(target, &its));
                (ReviewAfter::TargetChanged, why)
            }
            (false, false) => (ReviewAfter::BothChanged, both(&its)),
            // The fields of it are the same: what is made of them is not.
            (true, _) if matches(model, mark, then) => {
                let why = format!("the model counts other fields of {target} in a review");
                (ReviewAfter::ModelChanged, why)
            }
            (true, _) => {
                let mut why = format!("{target} had changed before the base");
                if !mine.is_empty() {
                    why.push_str(&format!("; {} since", of(item, &mine)));
                }
                (ReviewAfter::ChangedBefore, why)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::report::{ReportArgs, ReportResult, report};
    use std::path::{Path, PathBuf};

    fn git(dir: &Path, args: &[&str]) -> bool {
        let who = [
            "-c",
            "user.name=Zoe Zebra",
            "-c",
            "user.email=zoe@zebra.example",
        ];
        let out = crate::vcs::command_outside_repository("git")
            .current_dir(dir)
            .args(who)
            .args(args)
            .output();
        out.is_ok_and(|o| o.status.success())
    }

    fn id(n: usize) -> String {
        format!("aaaaaaaa-0000-4000-8000-{n:012}")
    }

    const MODEL: &str = "vcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: status, type: string, suspect: false}\n      - {name: level, type: string}\n  - name: test\n    fields:\n      - {name: key, type: string, unique: true}\nlinks:\n  - {name: verifies, from: test, to: req, review: true}\n";

    struct Project {
        _d: tempfile::TempDir,
        dir: PathBuf,
    }

    impl Project {
        /// A project with `R-1`, `R-2` and `T-1`, which verifies `R-1` by a reviewed link, in one
        /// commit; `None` without git.
        fn new() -> Option<Project> {
            let d = tempfile::tempdir().unwrap();
            let dir = d.path().canonicalize().unwrap();
            if !git(&dir, &["init", "-q", "-b", "main"]) {
                eprintln!("git is not installed: skipped");
                return None;
            }
            let p = Project { _d: d, dir };
            p.write("tyr-model.yaml", MODEL);
            p.write("r.md", &(req(1, "Hold.") + &req(2, "Release.")));
            p.write("t.md", &test(1, "Holds.", &[1]));
            p.review("T-1");
            p.commit();
            Some(p)
        }

        fn write(&self, file: &str, text: &str) {
            let at = self.dir.join(file);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(at, text).unwrap();
        }

        fn replace(&self, file: &str, from: &str, to: &str) {
            let text = std::fs::read_to_string(self.dir.join(file)).unwrap();
            assert!(text.contains(from), "{from} in\n{text}");
            self.write(file, &text.replace(from, to));
        }

        fn review(&self, item: &str) {
            let mut ws = Workspace::open(&self.dir, Access::ReadWrite).unwrap();
            let args = crate::api::review::ReviewArgs {
                items: vec![item.to_string()],
                ..Default::default()
            };
            crate::api::review::run(&mut ws, &args).unwrap();
        }

        fn commit(&self) {
            assert!(git(&self.dir, &["add", "-A"]));
            assert!(git(&self.dir, &["commit", "-qm", "Change by Zoe Zebra"]));
        }

        fn report(&self, base: &str) -> ReportResult {
            let ws = Workspace::open(&self.dir, Access::ReadOnly).unwrap();
            let args = ReportArgs {
                base: Some(base.to_string()),
                ..Default::default()
            };
            let r = report(&ws, &args).unwrap();
            let json = serde_json::to_string(&r).unwrap();
            assert!(!json.contains("Zebra") && !json.contains("zebra"), "{json}");
            r
        }

        /// Each review done since `base`: its item, what it followed, in words.
        fn why(&self, base: &str) -> Vec<(String, ReviewAfter, String)> {
            let rows = self.report(base).reviews.unwrap().rows;
            (rows.into_iter())
                .map(|r| (r.item, r.after, r.why))
                .collect()
        }

        #[track_caller]
        fn says(&self, base: &str, after: ReviewAfter, why: &str) {
            let got = self.why(base);
            assert_eq!(got, [("T-1".to_string(), after, why.to_string())]);
        }
    }

    fn req(n: usize, text: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n{text}\n</tyr-item>\n\n",
            id(n)
        )
    }

    fn test(n: usize, text: &str, to: &[usize]) -> String {
        let links: String = (to.iter())
            .map(|t| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(*t)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"test\" key=\"T-{n}\">\n{links}{text}\n</tyr-item>\n",
            id(10 + n)
        )
    }

    /// <tyr-item id="ffcc8e31-a81f-43ca-881c-a2a5495acb7d" type="unittest">
    /// A report says of each review whether the target changed, the test did too or not at all,
    /// wherever they stand and whatever they are called now: with a file renamed, a key changed,
    /// lines written otherwise, the link's type renamed. A review that a later change of the
    /// target overtook, a link removed and written again, one pointed at another item and a
    /// fingerprint of an earlier tyr written anew are told for what they are, a value that no
    /// review counts for no change, and nobody is named.
    /// <tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_review_followed() {
        use ReviewAfter::*;
        let only = "R-1 changed (text), T-1 did not";
        let Some(p) = Project::new() else { return };
        assert_eq!(p.why("HEAD"), []);
        // The target alone; committed or not.
        p.replace("r.md", "Hold.", "Hold it.");
        assert_eq!(p.why("HEAD"), [], "no review yet");
        p.review("T-1");
        p.says("HEAD", TargetChanged, only);
        // The status of the target is part of no review; line ends and a comment of none.
        p.replace("r.md", "key=\"R-1\"", "key=\"R-1\" status=\"done\"");
        p.says("HEAD", TargetChanged, only);
        p.commit();
        p.says("HEAD~1", TargetChanged, only);
        assert_eq!(p.why("HEAD"), []);
        // The test's file renamed and written with other line ends.
        std::fs::remove_file(p.dir.join("t.md")).unwrap();
        let there = test(1, "Holds.", &[1]).replace('\n', "\r\n");
        p.write("other/moved.md", &there);
        p.review("T-1");
        p.commit();
        p.says("HEAD~2", TargetChanged, only);
        // Its key, and the target's, which counts in a review.
        p.replace("other/moved.md", "key=\"T-1\"", "key=\"T-10\"");
        let got = p.why("HEAD~2");
        let both = "both changed: R-1 (text), T-10 (key)";
        assert_eq!(got, [("T-10".to_string(), BothChanged, both.to_string())]);
        p.replace("other/moved.md", "key=\"T-10\"", "key=\"T-1\"");
        p.replace("r.md", "key=\"R-1\"", "key=\"R-7\"");
        let suspect = "the link is suspect: R-7 is not as this review recorded it";
        p.says("HEAD~2", SuspectAgain, suspect);
        p.review("T-1");
        p.says(
            "HEAD~2",
            TargetChanged,
            "R-7 changed (text, key), T-1 did not",
        );
        p.says("HEAD", TargetChanged, "R-7 changed (key), T-1 did not");
        // Changed again after it, with the test too.
        p.replace("other/moved.md", "Holds.", "Holds long.");
        p.replace("r.md", "Hold it.", "Hold it still.");
        p.says("HEAD~2", SuspectAgain, suspect);

        // The link's type renamed in the model: the same review, or one after a change.
        let Some(p) = Project::new() else { return };
        p.replace("tyr-model.yaml", "name: verifies", "name: checks");
        p.replace("t.md", "type=\"verifies\"", "type=\"checks\"");
        assert_eq!(p.why("HEAD"), []);
        p.replace("r.md", "Hold.", "Hold it.");
        p.review("T-1");
        p.says("HEAD", BothChanged, "both changed: R-1 (text), T-1 (links)");

        // Removed and written again; pointed at another item; its item given another id.
        let Some(p) = Project::new() else { return };
        p.write("t.md", &test(1, "Holds.", &[]));
        p.commit();
        p.write("t.md", &test(1, "Holds.", &[1]));
        p.review("T-1");
        assert_eq!(p.why("HEAD~1"), [], "the review the base has");
        p.says("HEAD", NewLink, "the link is new");
        p.write("t.md", &test(1, "Holds.", &[2]));
        p.review("T-1");
        p.says("HEAD~1", NewLink, "the link is new");
        p.replace("t.md", &id(11), &id(12));
        p.says("HEAD~1", NewLink, "T-1 is new");

        // Suspect at the base; then the test changed as well.
        let Some(p) = Project::new() else { return };
        p.replace("r.md", "Hold.", "Hold it.");
        p.commit();
        p.review("T-1");
        p.says("HEAD", ChangedBefore, "R-1 had changed before the base");
        p.says("HEAD~1", TargetChanged, only);
        p.replace("t.md", "Holds.", "Holds long.");
        let why = "R-1 had changed before the base; T-1 changed (text) since";
        p.says("HEAD", ChangedBefore, why);

        // No review before.
        let Some(p) = Project::new() else { return };
        p.write("t.md", &test(1, "Holds.", &[1]));
        p.commit();
        p.review("T-1");
        p.says("HEAD", FirstReview, "no review recorded at the base");
        p.replace("t.md", "Holds.", "Holds long.");
        let why = "no review recorded at the base; T-1 changed (text)";
        p.says("HEAD", FirstReview, why);
        p.replace("r.md", "Hold.", "Hold it.");
        p.review("T-1");
        let why = "no review recorded at the base; both changed: R-1 (text), T-1 (text)";
        p.says("HEAD", FirstReview, why);

        // What counts in a review, and the form in which one is written.
        let Some(p) = Project::new() else { return };
        p.replace("r.md", "key=\"R-1\"", "key=\"R-1\" status=\"done\"");
        p.commit();
        p.replace("tyr-model.yaml", ", suspect: false", "");
        p.review("T-1");
        let why = "the model counts other fields of R-1 in a review";
        p.says("HEAD", ModelChanged, why);
        p.commit();
        let ws = Workspace::open(&p.dir, Access::ReadOnly).unwrap();
        let old = crate::review::older_fingerprint(&ws.project().model, ws.item(0));
        let now = ws.item(2).links[0].reviewed.clone().unwrap();
        p.replace("t.md", &now, &old);
        let why = "the same review, only written in another form";
        p.says("HEAD", SameReview, why);

        // Two items with one id.
        std::fs::copy(p.dir.join("t.md"), p.dir.join("u.md")).unwrap();
        let got = p.why("HEAD");
        assert_eq!(got.len(), 2);
        assert!(
            got.iter().all(|(_, after, _)| *after == NotKnown),
            "{got:?}"
        );
    }

    /// <tyr-item id="74e0f101-820e-4962-adcb-bfbc64c1e820" type="unittest">
    /// What a review followed is told from the two versions alone: of a review recorded on each
    /// of two branches, merged with and without a conflict of the marks, and of the branch
    /// squashed, the report says the same.
    /// <tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn whatever_lies_between() {
        let only = "R-1 changed (text), T-1 did not";
        let Some(p) = Project::new() else { return };
        let g = |args: &[&str]| assert!(git(&p.dir, args), "{args:?}");
        g(&["tag", "base"]);
        p.replace("r.md", "Hold.", "Hold it.");
        p.commit();
        g(&["switch", "-qc", "one"]);
        p.review("T-1");
        p.commit();
        g(&["switch", "-q", "main"]);
        p.review("T-1");
        p.write("other.txt", "x");
        p.commit();
        g(&["merge", "-q", "--no-edit", "one"]);
        p.says("base", ReviewAfter::TargetChanged, only);
        g(&["switch", "-qc", "squashed", "base"]);
        g(&["merge", "-q", "--squash", "main"]);
        p.says("base", ReviewAfter::TargetChanged, only);
        p.commit();
        p.says("base", ReviewAfter::TargetChanged, only);
        let v = p.report("base").verdict.unwrap().change.unwrap();
        let after: Vec<_> = v.reviews_after.into_iter().collect();
        assert_eq!(after, [(ReviewAfter::TargetChanged, 1)]);
    }

    /// <tyr-item id="69d06839-bdf6-418c-8f35-48f1a3ce6039" type="unittest">
    /// Of a link to an item of another project the report says what its review followed where
    /// that project's version at the base is known, as in one repository; in a repository of its
    /// own that the model names no version of, that the item changed since the last review, and
    /// that whether before the base is not known; and that the project is not available. A
    /// reference to that item written by id in place of its key is no change of the link's item.
    /// <tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn of_an_item_of_another_project() {
        for apart in [false, true] {
            let d = tempfile::tempdir().unwrap();
            let top = d.path().canonicalize().unwrap();
            let p = Project {
                dir: top.join("app"),
                _d: d,
            };
            let lib = Project {
                _d: tempfile::tempdir().unwrap(),
                dir: top.join("lib"),
            };
            let model = MODEL.replace(
                "vcs: git\n",
                "id: x/app\nvcs: git\nexternals:\n  - {id: x/lib, path: ../lib}\n",
            );
            let model = model.replace("to: req", "to: \"x/lib:req\"");
            p.write("tyr-model.yaml", &model);
            lib.write(
                "tyr-model.yaml",
                "id: x/lib\nvcs: git\nitems:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n",
            );
            lib.write("r.md", &req(1, "Hold."));
            let text = "Holds. <tyr-ref project=\"x/lib\" target=\"R-1\"/>";
            let link = test(1, text, &[1]).replace("target=", "project=\"x/lib\" target=");
            p.write("t.md", &link);
            p.review("T-1");
            let at = if apart { &p.dir } else { &top };
            if !git(at, &["init", "-q"]) {
                eprintln!("git is not installed: skipped");
                return;
            }
            if apart {
                assert!(git(&lib.dir, &["init", "-q"]));
                lib.commit();
            }
            let commit = |m: &str| git(at, &["add", "-A"]) && git(at, &["commit", "-qm", m]);
            assert!(commit("one"));
            // The same item, named by id: nothing of T-1 changed.
            p.replace("t.md", "target=\"R-1\"", &format!("target=\"{}\"", id(1)));
            assert!(p.report("HEAD").reviews_kept.is_none());
            lib.replace("r.md", "Hold.", "Hold it.");
            p.review("T-1");
            match apart {
                false => p.says(
                    "HEAD",
                    ReviewAfter::TargetChanged,
                    "x/lib:R-1 changed (text), T-1 did not",
                ),
                true => p.says(
                    "HEAD",
                    ReviewAfter::NotKnown,
                    "x/lib:R-1 changed since the review before, whether before the base is not known",
                ),
            }
            std::fs::rename(&lib.dir, top.join("gone")).unwrap();
            let why = "not known: project 'x/lib' is not available";
            p.says("HEAD", ReviewAfter::NotKnown, why);
        }
    }

    /// <tyr-item id="1fa55e31-31d8-465b-aee9-8181e6514f3e" type="unittest">
    /// A report names a link whose review the base had and the change left, with what changed in
    /// the item it is written in, by what counts in a review; not for another status, a link
    /// added, a changed file name or a fingerprint recorded anew, which is a review done; not one
    /// that is suspect, nor of an obsolete item, nor one of a new item. Nothing waits for it, and
    /// the verdict but for its number is as without it.
    /// <tyr-link type="verifies" target="7b8dcfbd-f80f-4d1a-81cc-71e6502dfc44"></tyr-link>
    /// </tyr-item>
    #[test]
    fn reviews_that_stand_though_their_item_changed() {
        let Some(p) = Project::new() else { return };
        let said = |base: &str| -> Vec<String> {
            let r = p.report(base);
            let change = r.verdict.as_ref().unwrap().change.as_ref().unwrap();
            let rows = (r.reviews_kept.as_ref()).map_or(Vec::new(), |k| k.rows.clone());
            assert_eq!(change.reviews_kept, rows.len());
            assert_eq!(change.first_kept.len(), rows.len().min(3));
            rows.iter().map(ReviewKept::words).collect()
        };
        let before = p.report("HEAD").verdict.unwrap().check;
        let before = (before.ok, before.warnings);
        let nothing = Vec::<String>::new();
        assert_eq!(said("HEAD"), nothing);
        let t = std::fs::read_to_string(p.dir.join("t.md")).unwrap();
        p.replace("t.md", "Holds.", "Holds long.");
        assert_eq!(said("HEAD"), ["T-1 → R-1 (text)"]);
        assert_eq!(p.why("HEAD"), [], "no review done");
        let v = p.report("HEAD").verdict.unwrap();
        assert_eq!((v.check.ok, v.check.warnings), before);
        assert_eq!((v.suspect, v.unreviewed), (Some(0), Some(0)));
        // Committed, and its file renamed.
        std::fs::rename(p.dir.join("t.md"), p.dir.join("moved.md")).unwrap();
        p.commit();
        assert_eq!(said("HEAD~1"), ["T-1 → R-1 (text)"]);
        assert_eq!(said("HEAD"), nothing);
        // Its target changed too: suspect, then reviewed again.
        p.replace("r.md", "Hold.", "Hold it.");
        assert_eq!(said("HEAD~1"), nothing);
        p.review("T-1");
        assert_eq!(said("HEAD~1"), nothing);
        p.says(
            "HEAD~1",
            ReviewAfter::BothChanged,
            "both changed: R-1 (text), T-1 (text)",
        );
        p.replace("r.md", "Hold it.", "Hold.");
        // Only what does not count, or nothing of the item.
        let Some(q) = Project::new() else { return };
        q.replace(
            "tyr-model.yaml",
            "  - name: test\n    fields:\n",
            "  - name: test\n    fields:\n      - {name: status, type: string, suspect: false}\n",
        );
        q.commit();
        let p = &q;
        let kept = |p: &Project| p.report("HEAD").reviews_kept.map_or(0, |k| k.count);
        for (from, to) in [
            ("key=\"T-1\"", "key=\"T-1\" status=\"done\""),
            (
                "Holds.",
                &format!("<tyr-link type=\"verifies\" target=\"{}\"/>\nHolds.", id(2)),
            ),
            ("key=\"T-1\"", "key=\"T-1\" obsolete=\"true\""),
            (&id(11), &id(12)),
        ] {
            p.write("t.md", &t.replace(from, to));
            if from == "key=\"T-1\"" && to.contains("obsolete") {
                p.replace("t.md", "Holds.", "Held.");
            }
            assert_eq!(kept(p), 0, "{to}");
        }
        p.write("t.md", &t.replace("Holds.", "Held."));
        assert_eq!(kept(p), 1);
        // Another name of the type in the model is no change of each of its items.
        p.replace("tyr-model.yaml", "name: test", "name: trial");
        p.replace("tyr-model.yaml", "from: test", "from: trial");
        p.write("t.md", &t.replace("type=\"test\"", "type=\"trial\""));
        assert_eq!(kept(p), 0);
    }

    /// <tyr-item id="b06e00d2-f7f2-427b-8b41-9d1890d9a23a" type="unittest">
    /// Of a link with the review of the base and another type than there, the report says which
    /// type it was and that its review was of that, and what changed in its item beside it. One
    /// of a type that the base did not review is new.
    /// A link written beside the one it was copied from is new, one whose type the model renamed
    /// has its review still, and one reviewed again after a change of the target is told as new.
    /// No link waits for a review by it.
    /// <tyr-link type="verifies" target="43b22810-b5ab-4899-83c3-269cab12358e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_link_of_another_type_than_its_review() {
        use ReviewAfter::*;
        let Some(p) = Project::new() else { return };
        p.replace(
            "tyr-model.yaml",
            "links:\n",
            "links:\n  - {name: verifies_part, from: test, to: req, review: true}\n",
        );
        p.replace("t.md", "type=\"verifies\"", "type=\"verifies_part\"");
        p.commit();
        let before = p.report("HEAD").verdict.unwrap().check;
        let before = (before.ok, before.warnings);
        let part = std::fs::read_to_string(p.dir.join("t.md")).unwrap();
        p.replace("t.md", "type=\"verifies_part\"", "type=\"verifies\"");
        let was = "the link was verifies_part; its review was of that";
        p.says("HEAD", TypeChanged, was);
        let r = p.report("HEAD");
        assert_eq!(r.reviews.unwrap().rows[0].was, "reviewed");
        let v = r.verdict.unwrap();
        assert_eq!((v.check.ok, v.check.warnings), before);
        assert_eq!((v.suspect, v.unreviewed), (Some(0), Some(0)));
        p.replace("t.md", "Holds.", "Holds long.");
        let both = format!("{was}; T-1 changed since (text)");
        p.says("HEAD", TypeChanged, &both);
        assert!(p.report("HEAD").reviews_kept.is_none());
        // A type that the base did not review.
        let ours = std::fs::read_to_string(p.dir.join("tyr-model.yaml")).unwrap();
        let theirs = ours.replacen("to: req, review: true", "to: req", 1);
        p.write("tyr-model.yaml", &theirs);
        let now = std::fs::read_to_string(p.dir.join("t.md")).unwrap();
        p.write("t.md", &part);
        p.commit();
        p.write("t.md", &now);
        p.says("HEAD", NewLink, "the link is new");
        p.write("tyr-model.yaml", &ours);
        p.says("HEAD~1", TypeChanged, &both);
        p.write("t.md", &part);
        p.commit();
        p.write("t.md", &now);
        // Suspect, and reviewed again.
        p.replace("r.md", "Hold.", "Hold it.");
        let suspect = "the link is suspect: R-1 is not as this review recorded it";
        p.says("HEAD", SuspectAgain, suspect);
        p.review("T-1");
        p.says("HEAD", NewLink, "the link is new");
        p.replace("r.md", "Hold it.", "Hold.");
        // Both types side by side.
        let line = part.lines().find(|l| l.contains("tyr-link")).unwrap();
        let other = line.replace("verifies_part", "verifies");
        p.write("t.md", &part.replace(line, &format!("{line}\n{other}")));
        p.says("HEAD", NewLink, "the link is new");
    }
}
