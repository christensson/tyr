//! What a merge joined that no branch had together (ADR 0068): an item that is decided
//! (`done:`) with another content than on any branch that has it decided. Both changes are
//! there, so nothing is lost, and nobody said yes to what they come to.

use schemars::JsonSchema;
use serde::Serialize;

use super::*;
use crate::decided;

/// A yes of one branch that stands beside another content in the merge.
#[derive(Debug, Clone, Serialize, JsonSchema)]
pub struct Joined {
    /// The field by which the item is decided, such as `status`.
    pub field: String,
    /// Its value.
    pub value: String,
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
        }
        out.sort_unstable();
        out.dedup();
        out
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
        let Part::Field(field) = part else {
            return None;
        };
        let it = |v: usize| at[v].first().map(|(s, k)| &s.items[*k]);
        let (then, now) = (it(by)?, it(0)?);
        let back = (decided::fields(model, &now.item_type))
            .find(|f| f.name == field)
            .and_then(decided::back);
        Some(Joined {
            back: back.map(str::to_string),
            field,
            value,
            by: self.revs[by].clone(),
            name: self.side_name(by),
            parts: decided::parts((model, then), (model, now)),
            item,
        })
    }
}

impl Joined {
    /// What says yes, in words.
    fn what(&self) -> String {
        format!("{} {}", self.field, self.value)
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
        if self.joined.is_empty() {
            return Vec::new();
        }
        let wide = self.joined.iter().map(|j| j.what().chars().count()).max();
        let wide = wide.unwrap_or_default();
        let rows = self.joined.iter().map(|j| {
            format!(
                "  {:<wide$}  {}{}  `tyr diff --base {}{head} {}`",
                j.what(),
                one_line(&j.item),
                j.with(),
                j.name,
                command_word(self.name(&j.item))
            )
        });
        let head = "Decided on a branch, with another content here:".to_string();
        std::iter::once(head).chain(rows).collect()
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
        for j in &self.joined {
            if !kinds.contains(&(&j.field, &j.value)) {
                kinds.push((&j.field, &j.value));
            }
        }
        let lines = kinds.into_iter().map(|(field, value)| {
            let these = || (self.joined.iter()).filter(|j| j.field == field && j.value == value);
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
}
