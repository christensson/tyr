//! What a merge joined that no branch had together (ADR 0068): an item that is decided
//! (`done:`) with another content than on any branch that has it decided, and a review that one
//! branch recorded in an item which another one changed. Both changes are there, so nothing is
//! lost, and nobody said yes to what they come to.
//!
//! An older review is left out: a review stays when its own item is reworded (ADR 0006), and each
//! merge of two edits would name all of them.

use std::collections::HashSet;

use schemars::JsonSchema;
use serde::Serialize;

use super::*;
use crate::api::flag_word;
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

/// The copies of an item in some versions, each by a number: two with one number are of one
/// content.
struct Contents {
    /// By version and copy.
    of: Vec<Vec<usize>>,
}

impl Contents {
    fn new<'p>(model: &Model, versions: impl IntoIterator<Item = &'p Read>) -> Contents {
        let mut distinct: Vec<Vec<(&Part, &String)>> = Vec::new();
        let mut number = |c: &'p Parts| {
            let has = content(model, c);
            distinct.iter().position(|d| *d == has).unwrap_or_else(|| {
                distinct.push(has);
                distinct.len() - 1
            })
        };
        let of = (versions.into_iter())
            .map(|v| v.copies.iter().map(&mut number).collect())
            .collect();
        Contents { of }
    }

    /// Whether versions `a` and `b` have a copy of one content.
    fn same(&self, a: usize, b: usize) -> bool {
        self.of[a].iter().any(|x| self.of[b].contains(x))
    }
}

/// What a review is of, and its value. By a link of any type: a type that has another name now
/// is no other review.
type Review<'p> = (&'p str, Option<&'p str>, &'p str);

fn review<'p>((part, value): (&'p Part, &'p String)) -> Option<Review<'p>> {
    match part {
        Part::Review(_, to, project) => Some((to, project.as_deref(), value)),
        _ => None,
    }
}

impl Look<'_> {
    /// What the merge has of an item with these `versions` that says yes to a content which no
    /// branch, nor the commit they went apart at, had it for. Each part is looked at once for
    /// each version, however many links the item has.
    pub(super) fn joined(&self, versions: &[Read]) -> Vec<Yes> {
        let model = &self.ws.project().model;
        let (merge, n) = (&versions[0], self.sides.len());
        let mut out: Vec<Yes> = Vec::new();
        if merge.obsolete() {
            return out;
        }
        let item_type = |m: &Parts| m.get(&Part::Type).cloned().unwrap_or_default();
        let says_yes = |m: &Parts| {
            let reviewed = |p: &Part| matches!(p, Part::Review(t, ..) if model.reviewed_type(t));
            m.keys().any(reviewed)
                || (decided::fields(model, &item_type(m))).any(|f| {
                    (m.get(&Part::Field(f.name.clone()))).is_some_and(|v| f.done.contains(v))
                })
        };
        if !merge.copies.iter().any(says_yes) {
            return out;
        }
        let contents = Contents::new(model, versions);
        // Not the start that is made of two: no commit has that.
        let real = 1..self.revs.len();
        for (m, now) in merge.copies.iter().zip(&contents.of[0]) {
            // The copies of a branch or a start with the same content.
            let alike = || {
                (real.clone()).flat_map(|v| {
                    (versions[v].copies.iter().zip(&contents.of[v]))
                        .filter(|(_, c)| *c == now)
                        .map(|(c, _)| c)
                })
            };
            for f in decided::fields(model, &item_type(m)) {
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
                    && !alike().any(|c| c.get(&part) == Some(value))
                {
                    out.push((by, part, value.clone()));
                }
            }
            self.joined_reviews(versions, &contents, m, alike().collect(), &mut out);
        }
        out.sort_unstable();
        out.dedup();
        out
    }

    /// The reviews of the copy `m` in the merge that a branch recorded since it left another
    /// one, which changed what counts of the item, into `out`; `alike`: the copies before with
    /// the content of `m`.
    fn joined_reviews(
        &self,
        versions: &[Read],
        contents: &Contents,
        m: &Parts,
        alike: Vec<&Parts>,
        out: &mut Vec<Yes>,
    ) {
        let model = &self.ws.project().model;
        let n = self.sides.len();
        let has: Vec<HashSet<Review>> = (versions.iter())
            .map(|v| v.copies.iter().flatten().filter_map(review).collect())
            .collect();
        let had: HashSet<Review> = alike.into_iter().flatten().filter_map(review).collect();
        // The same review in the form that `check --fix` writes now.
        let old_form: HashSet<_> = (has.iter().flatten())
            .filter(|(.., value)| crate::review::is_old_form(value))
            .map(|(to, project, _)| (*to, *project))
            .collect();
        for (part, value) in m {
            let (Part::Review(link_type, ..), Some(this)) = (part, review((part, value))) else {
                continue;
            };
            if !model.reviewed_type(link_type)
                || had.contains(&this)
                || old_form.contains(&(this.0, this.1))
            {
                continue;
            }
            let recorded = |i: usize| {
                let mut others = (1..=n).filter(|j| *j != i && versions[*j].there());
                others.any(|j| {
                    let mut starts = self.starts(i, j).into_iter();
                    starts.all(|b| match b.filter(|b| versions[*b].there()) {
                        Some(b) => !has[b].contains(&this) && !contents.same(j, b),
                        // New on both: theirs without the review, and written otherwise.
                        None => !has[j].contains(&this) && !contents.same(j, i),
                    })
                })
            };
            let by = (1..=n).find(|i| has[*i].contains(&this) && recorded(*i));
            out.extend(by.map(|by| (by, part.clone(), value.clone())));
        }
    }

    /// Of `yes`, what the files still have as the merge has it: `was` the item there, `now` in
    /// the files.
    pub(super) fn still_joined(&self, yes: &mut Vec<Yes>, was: &Read, now: &Read) {
        if now.obsolete() {
            yes.clear();
        }
        if yes.is_empty() {
            return;
        }
        let contents = Contents::new(&self.ws.project().model, [was, now]);
        yes.retain(|(_, part, value)| {
            let with = |r: &Read, v: usize| -> Vec<usize> {
                (r.copies.iter().zip(&contents.of[v]))
                    .filter(|(c, _)| c.get(part) == Some(value))
                    .map(|(_, content)| *content)
                    .collect()
            };
            let there = with(now, 1);
            with(was, 0).iter().any(|c| there.contains(c))
        });
    }

    /// `yes` of the item with the copies `at` in each version, as it is told.
    pub(super) fn tell_joined(
        &self,
        yes: Vec<Yes>,
        at: &[Vec<Copy>],
        item: &ItemSummary,
    ) -> Vec<Joined> {
        let model = &self.ws.project().model;
        // Of two copies, the one that says it.
        let copy = |v: usize, part: &Part, value: &String| -> Option<&Item> {
            let all = || at[v].iter().map(|(s, k)| &s.items[*k]);
            let says = |it: &&Item| parts_of(model, it).get(part) == Some(value);
            match at[v].len() {
                0 | 1 => all().next(),
                _ => all().find(says).or_else(|| all().next()),
            }
        };
        let current = match self.of_now && yes.iter().any(|y| matches!(y.1, Part::Review(..))) {
            true => Some(self.current(&item.id)),
            false => None,
        };
        let mut compared: Vec<((*const Item, *const Item), Vec<String>)> = Vec::new();
        let mut out = Vec::new();
        for (by, part, value) in yes {
            if current.as_ref().is_some_and(|c| {
                matches!(&part, Part::Review(t, to, p) if !c.contains(&(t.clone(), to.clone(), p.clone())))
            }) {
                continue;
            }
            let (Some(then), Some(now)) = (copy(by, &part, &value), copy(0, &part, &value)) else {
                continue;
            };
            let pair = (std::ptr::from_ref(then), std::ptr::from_ref(now));
            let parts = match compared.iter().find(|(of, _)| *of == pair) {
                Some((_, parts)) => parts.clone(),
                None => {
                    let parts = decided::parts((model, then), (model, now));
                    compared.push((pair, parts.clone()));
                    parts
                }
            };
            let mut told = Joined {
                field: None,
                value: None,
                link: None,
                by: self.revs[by].clone(),
                name: self.side_name(by),
                parts,
                back: None,
                to: String::new(),
                item: item.clone(),
            };
            match part {
                Part::Review(link_type, to, project) => {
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
                _ => continue,
            }
            out.push(told);
        }
        out
    }

    /// The links of item `id` whose review stands in the files, by type, target and project.
    /// One that does not stand is named by the check itself.
    fn current(&self, id: &str) -> HashSet<(String, String, Option<String>)> {
        let Some(&i) = self.ws.graph().by_id.get(id) else {
            return HashSet::new();
        };
        let links = &self.ws.item(i).links;
        (current_marks(self.ws, [i], None, None).iter())
            .map(|m| &links[m.link])
            .map(|l| {
                (
                    l.link_type.clone(),
                    canonical_id(&l.target),
                    l.project.clone(),
                )
            })
            .collect()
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
                crate::hint!(
                    "  {:<wide$}  {}{}  `tyr diff --base {}{head} {}`",
                    j.what(),
                    one_line(&j.item),
                    j.with(),
                    name_word(&j.name),
                    command_word(self.name(&j.item))
                )
            }));
        }
        out
    }

    /// The same below the merge `m` in the log of their item.
    pub(super) fn joined_in_log(&self, m: &str) -> impl Iterator<Item = String> {
        self.joined.iter().map(move |j| {
            crate::hint!(
                "kept of {}: {}, with another content{} (`tyr diff --base {} --head {m} {}`)",
                j.name,
                j.what(),
                j.with(),
                name_word(&j.name),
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
                Some((j, back)) => crate::hint!(
                    "read {them}, then leave {them} so or set {} back (`tyr set {} {}`)",
                    if n == 1 { "it" } else { "one" },
                    command_word(self.name(&j.item)),
                    flag_word(field, back)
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
