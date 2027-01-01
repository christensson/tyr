//! What a merge joined that no branch had together (ADR 0068): an item that is decided
//! (`done:`) with another content than on any branch that has it decided, and a review that one
//! branch recorded in an item which another one changed. Both changes are there, so nothing is
//! lost, and nobody said yes to what they come to.
//!
//! An older review is left out: a review stays when its own item is reworded (ADR 0006), and each
//! merge of two edits would name all of them.

use schemars::JsonSchema;
use serde::Serialize;

use super::*;
use crate::api::review::current_marks;
use crate::decided;

/// A yes of one branch that stands beside another content in the merge.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Joined {
    /// The field by which the item is decided, such as `status`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub field: Option<String>,
    /// Its value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    /// Or the link whose review it is: `refines R-3`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub link: Option<String>,
    /// The last commit of the branch that has it so.
    pub by: String,
    /// What the merge has otherwise than that branch: `type`, `text`, a field's name.
    pub parts: Vec<String>,
    pub item: ItemSummary,
    /// How a command names that branch.
    #[serde(skip)]
    name: String,
    /// The value that sets it back.
    #[serde(skip)]
    back: Option<String>,
    /// What the link points to, as messages name it.
    #[serde(skip)]
    to: String,
}

/// Of the item judged: the branch that has it, the part that says yes, and its value.
pub(super) type Yes = (usize, Part, String);

/// The parts of `of` that a yes is about.
fn content<'p>(model: &Model, of: &'p Parts) -> Vec<(&'p Part, &'p String)> {
    let item_type = of.get(&Part::Type).map_or("", String::as_str);
    of.iter()
        .filter(|(p, _)| is_content(model, item_type, p))
        .collect()
}

fn is_content(model: &Model, item_type: &str, part: &Part) -> bool {
    match part {
        Part::Type | Part::Text => true,
        Part::Field(f) | Part::Value(f, _) => decided::is_content(model, item_type, f),
        Part::Obsolete | Part::Link(..) | Part::Review(..) => false,
    }
}

/// Whether `of` has the review `value` of what `part` points to, by a link of any type: a type
/// that has another name now is no other review.
fn reviewed(of: &Parts, part: &Part, value: &str) -> bool {
    reviews(of, part).any(|v| v == value)
}

/// The reviews in `of` of what the review `part` is of.
fn reviews<'p>(of: &'p Parts, part: &Part) -> impl Iterator<Item = &'p String> {
    let Part::Review(_, to, project) = part else {
        unreachable!("asked of a review alone");
    };
    of.iter().filter_map(move |(p, v)| match p {
        Part::Review(_, t, q) if t == to && q == project => Some(v),
        _ => None,
    })
}

impl Look<'_> {
    /// What the merge has of an item with these `versions` that says yes to a content which no
    /// branch, nor the commit they went apart at, had it for.
    pub(super) fn joined(&self, versions: &[Read]) -> Vec<Yes> {
        let model = &self.ws.project().model;
        let (merge, n) = (&versions[0], self.sides.len());
        let mut out: Vec<Yes> = Vec::new();
        if merge.obsolete() {
            return out;
        }
        // Not the start that is made of two: no commit has that.
        let real = &versions[1..self.revs.len()];
        for m in &merge.copies {
            let now = content(model, m);
            let had = |part: &Part, value: &String| {
                (real.iter().flat_map(|v| &v.copies))
                    .any(|c| c.get(part) == Some(value) && content(model, c) == now)
            };
            let item_type = m.get(&Part::Type).map_or("", String::as_str);
            for f in decided::fields(model, item_type) {
                let part = Part::Field(f.name.clone());
                let Some(value) = m.get(&part).filter(|v| f.done.contains(v)) else {
                    continue;
                };
                // A value that no branch has was given in the merge, to what stands there.
                let by = (1..=n).find(|i| {
                    let mut copies = versions[*i].copies.iter();
                    copies.any(|c| c.get(&part) == Some(value))
                });
                if let Some(by) = by
                    && !had(&part, value)
                {
                    out.push((by, part, value.clone()));
                }
            }
            for (part, value) in m {
                let Part::Review(link_type, ..) = part else {
                    continue;
                };
                // The same review in the form that `check --fix` writes now.
                let old_form = || {
                    (versions.iter().flat_map(|v| &v.copies))
                        .any(|c| reviews(c, part).any(|v| crate::review::is_old_form(v)))
                };
                let had = || {
                    (real.iter().flat_map(|v| &v.copies))
                        .any(|c| reviewed(c, part, value) && content(model, c) == now)
                };
                if !model.reviewed_type(link_type) || had() || old_form() {
                    continue;
                }
                let by = (1..=n).find(|i| self.joined_review(versions, part, value, *i));
                out.extend(by.map(|by| (by, part.clone(), value.clone())));
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// Whether branch `i` recorded the review `value` since it left another branch, and that one
    /// changed what counts of the item.
    fn joined_review(&self, versions: &[Read], part: &Part, value: &str, i: usize) -> bool {
        let model = &self.ws.project().model;
        let has = |v: usize| (versions[v].copies.iter()).any(|c| reviewed(c, part, value));
        let same = |a: usize, b: usize| {
            (versions[a].copies.iter()).any(|a| {
                (versions[b].copies.iter()).any(|b| content(model, a) == content(model, b))
            })
        };
        let others = (1..=self.sides.len()).filter(|j| *j != i && versions[*j].there());
        has(i)
            && others.into_iter().any(|j| {
                (self.starts(i, j).into_iter()).all(|b| match b.filter(|b| versions[*b].there()) {
                    Some(b) => !has(b) && !same(j, b),
                    // New on both: theirs without the review, and written otherwise.
                    None => !has(j) && !same(j, i),
                })
            })
    }

    /// Of `yes`, what the files still have as the merge has it: `was` the item there, `now` in
    /// the files.
    pub(super) fn still_joined(&self, yes: &mut Vec<Yes>, was: &Read, now: &Read) {
        let model = &self.ws.project().model;
        yes.retain(|(_, part, value)| {
            let with = |r: &Read, of: Option<&[(&Part, &String)]>| {
                (r.copies.iter()).any(|c| {
                    c.get(part) == Some(value) && of.is_none_or(|of| content(model, c) == of)
                })
            };
            !now.obsolete()
                && (was.copies.iter())
                    .filter(|c| c.get(part) == Some(value))
                    .any(|c| with(now, Some(&content(model, c))))
        });
    }

    /// `yes` of the item with the copies `at` in each version, as it is told.
    pub(super) fn tell_joined(
        &self,
        (by, part, value): Yes,
        at: &[Vec<Copy>],
        item: ItemSummary,
    ) -> Option<Joined> {
        let model = &self.ws.project().model;
        let it = |v: usize| at[v].first().map(|(s, k)| &s.items[*k]);
        let (then, now) = (it(by)?, it(0)?);
        let mut told = Joined {
            field: None,
            value: None,
            link: None,
            by: self.revs[by].clone(),
            name: self.side_name(by),
            parts: decided::parts((model, then), (model, now)),
            back: None,
            to: String::new(),
            item,
        };
        match part {
            Part::Review(link_type, to, project) => {
                if self.of_now && !self.is_current(&now.id, &link_type, &to, project.as_deref()) {
                    return None;
                }
                told.to = self.target(&to, &project);
                told.link = Some(format!("{link_type} {}", told.to));
            }
            Part::Field(field) => {
                told.back = (decided::fields(model, &now.item_type))
                    .find(|f| f.name == field)
                    .and_then(decided::back)
                    .map(str::to_string);
                told.field = Some(field);
                told.value = Some(value);
            }
            _ => return None,
        }
        Some(told)
    }

    /// Whether the review of this link of item `id` stands in the files. One that does not is
    /// named by the check itself.
    fn is_current(&self, id: &str, link_type: &str, to: &str, project: Option<&str>) -> bool {
        let Some(&i) = self.ws.graph().by_id.get(id) else {
            return false;
        };
        let links = &self.ws.item(i).links;
        (current_marks(self.ws, [i], Some(link_type), None).iter())
            .map(|m| &links[m.link])
            .any(|l| canonical_id(&l.target) == to && l.project.as_deref() == project)
    }
}

impl Joined {
    /// The field and the value by which it is decided.
    fn decided(&self) -> Option<(&str, &str)> {
        self.field.as_deref().zip(self.value.as_deref())
    }

    /// What says yes, in words.
    fn what(&self) -> String {
        match (&self.link, &self.field, &self.value) {
            (Some(link), ..) => format!("review of {link}"),
            (_, Some(field), Some(value)) => format!("{field} {value}"),
            _ => String::new(),
        }
    }

    /// Whether one of its parts is taken by `keep`, by the words [`NotKept::parts`] has.
    pub(super) fn kept_by(&self, keep: impl Fn(&str) -> bool) -> bool {
        let yes = match &self.field {
            Some(field) => keep(field),
            None => keep(&self.what()),
        };
        yes || self.parts.iter().any(|p| keep(p))
    }

    /// What of it is to be told first, then by what.
    pub(super) fn order(&self) -> (bool, String) {
        (self.link.is_some(), self.what())
    }

    fn with(&self) -> String {
        match self.parts.is_empty() {
            true => String::new(),
            false => format!(" ({})", self.parts.join(", ")),
        }
    }
}

impl NotKept {
    /// The lines of `tyr diff --commit` about them; `head`: the merge, as its commands name it.
    pub(super) fn joined_rows(&self, head: &str) -> Vec<String> {
        let mut out = Vec::new();
        for (what, reviews) in [("Decided", false), ("Reviewed", true)] {
            let these = || (self.joined.iter()).filter(|j| j.link.is_some() == reviews);
            let Some(wide) = these().map(|j| j.what().chars().count()).max() else {
                continue;
            };
            out.push(format!("{what} on a branch, with another content here:"));
            out.extend(these().map(|j| {
                format!(
                    "  {:<wide$}  {}{}  `tyr diff --base {}{head} {}`",
                    j.what(),
                    one_line(&j.item),
                    j.with(),
                    j.name,
                    command_word(self.name(&j.item))
                )
            }));
        }
        out
    }

    /// The same below the merge `m` in the log of their item.
    pub(super) fn joined_in_log(&self, m: &str) -> impl Iterator<Item = String> {
        self.joined.iter().map(move |j| {
            format!(
                "kept of {}: {}, with another content{} (`tyr diff --base {} --head {m} {}`)",
                j.name,
                j.what(),
                j.with(),
                j.name,
                command_word(self.name(&j.item))
            )
        })
    }

    /// What `tyr check` says of them; `by`: the merge, as its sentences end with it.
    pub(super) fn joined_warnings(&self, by: &str) -> Vec<String> {
        let mut kinds: Vec<(&str, &str)> = Vec::new();
        for kind in self.joined.iter().filter_map(Joined::decided) {
            if !kinds.contains(&kind) {
                kinds.push(kind);
            }
        }
        let lines = kinds.into_iter().map(|(field, value)| {
            let these = || (self.joined.iter()).filter(|j| j.decided() == Some((field, value)));
            let (names, n) = self.named(these().map(|j| &j.item));
            let (are, them) = are(n);
            let content = match these().any(|j| j.parts.iter().any(|p| p == "text")) {
                true if n == 1 => "a text",
                true => "texts",
                false => "values",
            };
            let first = these().find(|j| j.back.is_some());
            let how = match first.and_then(|j| Some((j, j.back.as_ref()?))) {
                Some((j, back)) => format!(
                    "read {them}, then leave {them} so or set {} back (`tyr set {} {field}={}`)",
                    if n == 1 { "it" } else { "one" },
                    command_word(self.name(&j.item)),
                    command_word(back)
                ),
                None => format!("read {them}"),
            };
            format!(
                "warning: {names} {are} {value} by {by} with {content} that no branch had {value}: \
                 {how}"
            )
        });
        lines.collect()
    }

    /// The same of the reviews; `this`: the merge, as its sentences begin; `shows`: the commands
    /// that show what is otherwise than on the branches named.
    pub(super) fn joined_reviews_warning(
        &self,
        this: &str,
        shows: impl Fn(Vec<&str>) -> String,
    ) -> Option<String> {
        let all: Vec<&Joined> = self.joined.iter().filter(|j| j.link.is_some()).collect();
        let mut names: Vec<String> = (all.iter())
            .map(|j| format!("{} → {}", self.name(&j.item), j.to))
            .collect();
        names.dedup();
        let more = names.len().saturating_sub(NAMED);
        names.truncate(NAMED);
        let mut named = names.join(", ");
        if more > 0 {
            named.push_str(&format!(" and {more} more"));
        }
        let mut bases: Vec<&str> = all.iter().map(|j| j.name.as_str()).collect();
        bases.sort_unstable();
        bases.dedup();
        let (reviews, them) = match names.len() {
            0 => return None,
            1 => ("a review of an item", "it"),
            _ => ("reviews of items", "them"),
        };
        Some(format!(
            "warning: {this} keeps {reviews} that another branch changed: {named}; read {them} \
             again ({})",
            shows(bases)
        ))
    }
}
