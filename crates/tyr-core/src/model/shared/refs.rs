//! Whose item types a taken definition names (ADR 0048).
//!
//! On its way from the project that defines it, a definition's names are marked with the
//! project they are of ([`mark`]); at each project on the way that takes the very type, by
//! where it is defined, the name becomes that project's ([`Resolver::rename`]). In the
//! opened project a name of its own is written plain, another one `PROJECT:NAME`. A name the
//! definition writes with a project itself is never marked: it stays that project's.

use super::super::raw::{OneOrMany, RawException, RawLink, RawRequire, RawRequirement};
use super::super::{qualified, split_qualified};
use super::{Entry, Kind, Resolver};

/// Starts a marked name: no name in a model holds it.
const MARK: char = '\u{1}';

/// The project and name of a marked name; `None` for one written with its project.
fn marked(t: &str) -> Option<(&str, &str)> {
    split_qualified(t.strip_prefix(MARK)?)
}

fn mark_as(project: &str, name: &str) -> String {
    format!("{MARK}{}", qualified(project, name))
}

/// `t` as a model writes it: plain when it is a name of `own`, else with its project.
fn plain(t: &str, own: &str) -> String {
    let t = t.strip_prefix(MARK).unwrap_or(t);
    match split_qualified(t) {
        Some((p, name)) if p == own => name.to_string(),
        _ => t.to_string(),
    }
}

/// Each name of an item type in `e`, to be changed in place.
fn each(e: &mut Entry, f: &mut dyn FnMut(Kind, &mut String)) {
    let mut list = |kind: Kind, l: &mut OneOrMany| {
        let mut v = std::mem::take(l).into_vec();
        v.iter_mut().for_each(|t| f(kind, t));
        *l = OneOrMany::Many(v);
    };
    if let Entry::Links(rules) = e {
        for r in rules {
            list(Kind::Item, &mut r.from);
            list(Kind::Item, &mut r.to);
        }
    }
}

/// Mark the names `e`, defined in `home`, writes without a project as `home`'s.
pub(super) fn mark(e: &mut Entry, home: &str) {
    each(e, &mut |_, t| {
        if !t.contains(':') {
            *t = mark_as(home, t.trim());
        }
    });
}

impl Resolver<'_> {
    /// Make the marked names in `e` those of `at` where it takes the very definition.
    pub(super) fn rename(&mut self, at: &str, e: &mut Entry) {
        each(e, &mut |kind, t| {
            let Some((p, name)) = marked(t) else { return };
            if p == at {
                return;
            }
            let home = self.home(p, kind, name);
            if home.is_some() && home == self.home(at, kind, name) {
                *t = mark_as(at, name);
            }
        });
    }

    /// The project that defines `kind` `name` of project `at`; `None` where the way there
    /// does not end, which resolving it reports.
    fn home(&mut self, at: &str, kind: Kind, name: &str) -> Option<String> {
        let mut at = at.to_string();
        let mut way: Vec<String> = Vec::new();
        while !way.contains(&at) {
            let Some(Ok(p)) = self.projects.get(&at) else {
                return None;
            };
            let Some(next) = p.next(kind, name)? else {
                return Some(at);
            };
            let dir = p.dir.clone();
            self.load(&at, &dir, &next).ok()?;
            way.push(std::mem::replace(&mut at, next.id));
        }
        None
    }
}

/// The rules of a taken link type as the opened project reads them ([`links`]).
pub(super) struct Links {
    pub(super) rules: Vec<RawLink>,
    /// What does not hold here: `hw_test → hw_req (hw_test is not taken)`.
    pub(super) left_out: Vec<String>,
    /// The types rules start at that are not taken, with their projects.
    pub(super) missing: Vec<(String, String)>,
}

/// The link rules `rules` as the project `own` reads them; `has`: it has an item type of its
/// own of that name.
///
/// A rule starts at the types taken too, the others left out: this project writes no items
/// of them. Its targets are this project's own where taken, else the other project's. That
/// each of the other project's items has such a link is not asked for here, which is that
/// project's duty, but said to be excepted, so that `tyr events` does not miss it either;
/// that each of this project's items has one to them is asked for.
pub(super) fn links(rules: Vec<RawLink>, own: &str, has: &dyn Fn(&str) -> bool) -> Links {
    let mut out = Links {
        rules: Vec::new(),
        left_out: Vec::new(),
        missing: Vec::new(),
    };
    for mut r in rules {
        let from = std::mem::take(&mut r.from).into_vec();
        let to = std::mem::take(&mut r.to).into_vec();
        let any = from.is_empty();
        let (gone, from): (Vec<String>, Vec<String>) =
            (from.into_iter()).partition(|t| marked(t).is_some_and(|(p, _)| p != own));
        if !gone.is_empty() {
            let name = |t: &String| marked(t).map_or(t.clone(), |(_, n)| n.to_string());
            let names: Vec<String> = gone.iter().map(name).collect();
            let ends = match to.is_empty() {
                true => "any type".to_string(),
                false => to.iter().map(name).collect::<Vec<_>>().join(", "),
            };
            let why = match names.iter().any(|n| has(n)) {
                true => "the types here of that name are this model's own",
                false if names.len() > 1 => "not taken",
                false => "it is not taken",
            };
            let line = format!("{} → {ends} ({why})", names.join(", "));
            if !out.left_out.contains(&line) {
                out.left_out.push(line);
            }
            for (p, n) in gone.iter().filter_map(|t| marked(t)) {
                let x = (p.to_string(), n.to_string());
                if !out.missing.contains(&x) {
                    out.missing.push(x);
                }
            }
        }
        if from.is_empty() && !any {
            continue;
        }
        r.taken = true;
        r.from = OneOrMany::Many(from.iter().map(|t| plain(t, own)).collect());
        let (theirs, ours): (Vec<String>, Vec<String>) = (to.iter())
            .map(|t| plain(t, own))
            .partition(|t| split_qualified(t).is_some());
        if theirs.is_empty() {
            r.to = OneOrMany::Many(ours);
            out.rules.push(r);
            continue;
        }
        let mut into = RawLink {
            to: OneOrMany::Many(theirs.clone()),
            require_incoming: theirs_to_ask(&theirs),
            ..r.clone()
        };
        if !ours.is_empty() {
            // A link of the name counts under whichever rule: asked for once.
            into.require_outgoing = RawRequire::No;
            r.to = OneOrMany::Many(ours);
            out.rules.push(r);
        }
        out.rules.push(into);
    }
    out
}

/// `require_incoming` of a rule into items of other projects (`types`), written so that it
/// asks for nothing and `tyr events` finds them excepted (ADR 0049).
fn theirs_to_ask(types: &[String]) -> RawRequire {
    let mut projects: Vec<&str> = Vec::new();
    for (p, _) in types.iter().filter_map(|t| split_qualified(t)) {
        if !projects.contains(&p) {
            projects.push(p);
        }
    }
    let reason = match projects.as_slice() {
        [one] => format!("{one} asks for what its own items need."),
        all => format!("{} ask for what their own items need.", all.join(" and ")),
    };
    RawRequire::Object(RawRequirement {
        any_of: None,
        except: Some(vec![RawException {
            items: "true".into(),
            reason: Some(reason),
        }]),
        severity: Some("off".into()),
    })
}
