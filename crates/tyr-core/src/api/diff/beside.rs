//! What a diff limited to some parts (`only`, `fields`, `ignore_whitespace`) leaves out: the
//! parts not asked for in which an item changed all the same, so that no answer reads as if it
//! did not change.

use std::collections::{BTreeMap, HashMap};

use schemars::JsonSchema;
use serde::Serialize;

use super::*;

/// What changed in parts not asked for, and is not shown.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, JsonSchema)]
pub struct Beside {
    /// What was asked for: `links`, `text`, `fields`, or a field's name; empty for all but white
    /// space.
    pub asked: Vec<String>,
    /// Items that changed only in parts not asked for.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub items: usize,
    /// Items listed that changed in such parts too.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub also: usize,
    /// Those parts (`links`, `text`, a field's name, `white space`, `formatting`), with how many
    /// items changed there.
    pub parts: BTreeMap<String, usize>,
}

pub(super) fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// Counts what the diffs of a limited comparison leave out.
pub(super) struct Counting<'a> {
    opts: &'a Options,
    found: Beside,
}

impl<'a> Counting<'a> {
    /// `None` where everything is compared.
    pub(super) fn of(sel: &Selection, opts: &'a Options) -> Option<Counting<'a>> {
        if sel.everything() && !opts.ignore_whitespace {
            return None;
        }
        let parts = [
            (Part::Fields, "fields"),
            (Part::Links, "links"),
            (Part::Text, "text"),
        ];
        let named = (parts.iter())
            .filter(|(p, _)| sel.only.contains(p) && (*p != Part::Fields || sel.fields.is_empty()))
            .map(|(_, name)| name.to_string());
        let asked = named.chain(sel.fields.iter().cloned()).collect();
        Some(Counting {
            opts,
            found: Beside {
                asked,
                ..Default::default()
            },
        })
    }

    /// Of the items `ids` and the documents that `document` takes, in both versions `v` of
    /// `project` (an external one: `pid`), what `shown`, their limited diffs, do not say.
    pub(super) fn add(
        &mut self,
        (project, pid): (&crate::scan::Project, Option<&str>),
        v: &Versions,
        ids: &[String],
        document: &dyn Fn(&ItemDiff) -> bool,
        shown: &[ItemDiff],
    ) {
        let all = Selection {
            only: &[],
            fields: &[],
        };
        let opts = Options {
            ignore_whitespace: false,
            ..*self.opts
        };
        let items = ids.iter().filter_map(|id| {
            let (old, new) = (v.before.get(id)?, v.now.get(id)?);
            Some(compare(
                None,
                project,
                pid,
                v,
                (Some(old), Some(new)),
                &all,
                &opts,
            ))
        });
        let documents = super::super::history::document::diffs(&project.model, pid, v, &all);
        let whole = items.chain(documents.into_iter().filter(document));
        // Two items may share an id, and documents may have none.
        let key = |d: &ItemDiff| (d.item.id.clone(), d.item.file.clone(), d.item.line);
        let shown: HashMap<_, &ItemDiff> = (shown.iter())
            .filter(|d| d.item.project.as_deref() == pid)
            .map(|d| (key(d), d))
            .collect();
        for w in whole.filter(|w| w.change == ItemChange::Modified) {
            let d = shown.get(&key(&w)).copied();
            let none = unchanged(w.item.clone());
            let parts = not_shown(&w, d.unwrap_or(&none), self.opts);
            if parts.is_empty() {
                continue;
            }
            match d.is_some_and(|d| d.change != ItemChange::Unchanged) {
                true => self.found.also += 1,
                false => self.found.items += 1,
            }
            for p in parts {
                *self.found.parts.entry(p).or_default() += 1;
            }
        }
    }

    pub(super) fn done(self) -> Option<Beside> {
        (!self.found.parts.is_empty()).then_some(self.found)
    }
}

/// The parts that changed in `whole` and that `d`, made with `opts`, does not show, by name.
pub(super) fn not_shown(whole: &ItemDiff, d: &ItemDiff, opts: &Options) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if whole.links.len() > d.links.len() {
        out.push("links".into());
    }
    if let Some(all) = &whole.text {
        let changed = |t: &TextDiff| -> usize {
            let lines = t.hunks.iter().flat_map(|h| &h.lines);
            lines.filter(|l| l.op != crate::diff::Op::Equal).count()
        };
        let same_words = || all.old.split_whitespace().eq(all.new.split_whitespace());
        match &d.text {
            None if opts.ignore_whitespace && same_words() => out.push("white space".into()),
            None => out.push("text".into()),
            // Beside words that changed, lines of which only the white space did.
            Some(t) if opts.ignore_whitespace && changed(t) < changed(all) => {
                out.push("white space".into());
            }
            Some(_) => {}
        }
    }
    out.extend(
        (whole.fields.iter())
            .filter(|f| !d.fields.iter().any(|x| x.name == f.name))
            .map(|f| f.name.clone()),
    );
    if whole.formatting_only && !d.formatting_only {
        out.push("formatting".into());
    }
    out
}

/// `a, b AND c`.
pub fn listed<'a>(names: impl IntoIterator<Item = &'a str>, and: &str) -> String {
    let names: Vec<&str> = names.into_iter().collect();
    match names.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} {and} {last}", rest.join(", ")),
        _ => names.concat(),
    }
}

/// `Not shown: 2 items, changed only in text or links; 1 item above changed there too`: of
/// `items` and `also` items, what changed in `parts` and is not shown; `which`: the items meant.
pub fn not_shown_line(
    (items, also): (usize, usize),
    which: &str,
    parts: &BTreeMap<String, usize>,
) -> Option<String> {
    let count = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
    let parts = listed(parts.keys().map(String::as_str), "or");
    Some(match (items, also) {
        (0, 0) => return None,
        (0, also) => format!("Not shown: {parts} of {} above, changed too", count(also)),
        (n, also) => format!(
            "Not shown: {}{which}, changed only in {parts}{}",
            count(n),
            match also {
                0 => String::new(),
                a => format!("; {} above changed there too", count(a)),
            }
        ),
    })
}

impl DiffResult {
    /// What a diff without a change says: what did not change, before the versions are named, and
    /// what stands after them: what changed all the same, if anything did. `No link of SW-1
    /// changed` and `its text did`.
    pub fn nothing_changed(&self) -> (String, Option<String>) {
        let beside = self.beside.as_ref();
        let asked = |b: &Beside| {
            let one = b.asked.iter().map(|a| match a.as_str() {
                "links" => "link",
                "fields" => "field",
                a => a,
            });
            match b.asked.is_empty() {
                true => "Nothing".to_string(),
                false => format!("No {}", listed(one, "or")),
            }
        };
        let of = match self.scope.as_slice() {
            [] => String::new(),
            all => format!(" in {}", listed(all.iter().map(String::as_str), "or")),
        };
        match (self.items.first(), beside) {
            (Some(d), Some(b)) => {
                let name = d.item.key.as_deref().unwrap_or(&d.item.short_id);
                let parts = listed(b.parts.keys().map(String::as_str), "and");
                let what = format!("{} of {name} changed", asked(b));
                (what, Some(format!("its {parts} did")))
            }
            (Some(d), None) => {
                let name = d.item.key.as_deref().unwrap_or(&d.item.short_id);
                (format!("{name} did not change"), None)
            }
            (None, Some(b)) => (format!("{} of an item{of} changed", asked(b)), None),
            (None, None) => (format!("No item{of} changed"), None),
        }
    }

    /// The line of what a limited diff leaves out; of one item that did not change in what was
    /// asked for, [`DiffResult::nothing_changed`] in a sentence.
    pub fn not_shown(&self) -> Option<String> {
        let b = self.beside.as_ref()?;
        match self.items.as_slice() {
            [d] if d.change == ItemChange::Unchanged => {
                let (what, other) = self.nothing_changed();
                Some(format!("{what} ({}).", other?))
            }
            _ => not_shown_line((b.items, b.also), "", &b.parts),
        }
    }
}
