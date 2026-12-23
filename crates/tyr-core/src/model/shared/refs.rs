//! Whose item types and links a taken definition names (ADR 0048).
//!
//! On its way from the project that defines it, a definition's names are marked with the
//! project they are of ([`mark`]); at each project on the way that takes the very type, by
//! where it is defined, the name becomes that project's ([`Resolver::rename`]). In the
//! opened project a name of its own is written plain, another one `PROJECT:NAME`. A name the
//! definition writes with a project itself is never marked: it stays that project's.

use super::super::raw::{OneOrMany, RawEvent, RawException, RawLink, RawRequire, RawRequirement};
use super::super::{qualified, split_qualified};
use super::{Entry, Kind, Resolver};
use crate::query::Query;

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

/// The requirements of a rule, each with its key.
fn requires(r: &mut RawLink) -> impl Iterator<Item = (&'static str, &mut RawRequirement)> {
    let both = [
        ("require_incoming", &mut r.require_incoming),
        ("require_outgoing", &mut r.require_outgoing),
    ];
    both.into_iter().filter_map(|(key, x)| match x {
        RawRequire::Object(o) => Some((key, o)),
        _ => None,
    })
}

/// Each name in `e` of an item type, or of a link type that events are judged through, that
/// meets a requirement too or that an exception's query asks for, to be changed in place.
fn each(e: &mut Entry, f: &mut dyn FnMut(Kind, &mut String)) {
    fn list(f: &mut dyn FnMut(Kind, &mut String), kind: Kind, l: &mut OneOrMany) {
        let mut v = std::mem::take(l).into_vec();
        v.iter_mut().for_each(|t| f(kind, t));
        *l = OneOrMany::Many(v);
    }
    match e {
        Entry::Links(rules) => {
            for r in rules {
                list(f, Kind::Item, &mut r.from);
                list(f, Kind::Item, &mut r.to);
                for (_, o) in requires(r) {
                    for l in o.any_of.iter_mut().flatten() {
                        f(Kind::Link, l);
                    }
                    for x in o.except.iter_mut().flatten() {
                        x.links.iter_mut().for_each(|l| f(Kind::Link, l));
                    }
                }
            }
        }
        Entry::Event(ev) => {
            list(f, Kind::Item, &mut ev.targets);
            if let Some(o) = &mut ev.outcome {
                list(f, Kind::Link, &mut o.through);
            }
        }
        Entry::FieldType(_) | Entry::Item(_) | Entry::EventSource(_) => {}
    }
}

/// Mark the names `e`, defined in `home`, writes without a project as `home`'s.
pub(super) fn mark(e: &mut Entry, home: &str) {
    if let Entry::Links(rules) = e {
        for (_, o) in rules.iter_mut().flat_map(requires) {
            for x in o.except.iter_mut().flatten() {
                // A query that cannot be read is told where the model is checked.
                if let Ok(q) = Query::compile(x.items.trim()) {
                    x.links = q.reads_of().links.into_iter().collect();
                }
            }
        }
    }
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
    /// What does not hold here: `hw_test → hw_req (it is not taken)`.
    pub(super) left_out: Vec<String>,
    /// The types rules start at that are not taken, with their projects.
    pub(super) missing: Vec<(String, String)>,
    /// The link types a requirement of this project's items means and that this project does
    /// not take: where it is named, its project and its name.
    pub(super) other: Vec<(String, String, String)>,
}

/// The link rules `rules` as the project `own` reads them; `whose`: where its item type of
/// that name is from (`this model's own`, `taken from acme/rig`), `None` without one.
///
/// A rule starts at the types taken too, the others left out: this project writes no items
/// of them. Its targets are this project's own where taken, else the other project's. That
/// each of the other project's items has such a link is not asked for here, which is that
/// project's duty, but said to be excepted, so that `tyr events` does not miss it either;
/// that each of this project's items has one to them is asked for.
pub(super) fn links(
    rules: Vec<RawLink>,
    own: &str,
    whose: &dyn Fn(&str) -> Option<String>,
) -> Links {
    let mut out = Links {
        rules: Vec::new(),
        left_out: Vec::new(),
        missing: Vec::new(),
        other: Vec::new(),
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
            let here: Vec<Option<String>> = names.iter().map(|n| whose(n)).collect();
            let why = match here.as_slice() {
                [None] => "it is not taken".to_string(),
                [Some(w)] => format!("the item type here of that name is {w}"),
                all if all.iter().all(Option::is_none) => "not taken".to_string(),
                all => (names.iter().zip(all))
                    .map(|(n, w)| match w {
                        None => format!("{n} is not taken"),
                        Some(w) => format!("{n} here is {w}"),
                    })
                    .collect::<Vec<_>>()
                    .join("; "),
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
    for (key, o) in out.rules.iter_mut().flat_map(requires) {
        let mut read = |l: &mut String, how: String| {
            let Some((p, n)) = marked(l) else { return };
            let x = (how, p.to_string(), n.to_string());
            *l = x.2.clone();
            if x.1 != own && !out.other.contains(&x) {
                out.other.push(x);
            }
        };
        for l in o.any_of.iter_mut().flatten() {
            read(l, format!("{key} is also met by"));
        }
        for (k, x) in o.except.iter_mut().flatten().enumerate() {
            let letter = crate::api::events::letter(k);
            for l in &mut x.links {
                read(l, format!("{key}: except ({letter}) asks for"));
            }
        }
    }
    out
}

/// Write the names of a taken event type as the project `own` reads them: its targets are
/// this project's items of the types taken too, else the other project's, and each is judged
/// through the links of its own project. Returns the link types, with their projects, that
/// this project's items are judged through and that it does not take.
pub(super) fn event(ev: &mut RawEvent, own: &str) -> Vec<(String, String)> {
    let targets = std::mem::take(&mut ev.targets).into_vec();
    // Of the names the definition writes without a project: where its own items are.
    let mut projects: Vec<&str> = Vec::new();
    for (p, _) in targets.iter().filter_map(|t| marked(t)) {
        if !projects.contains(&p) {
            projects.push(p);
        }
    }
    let mut missing = Vec::new();
    if let Some(o) = &mut ev.outcome {
        let mut through: Vec<String> = Vec::new();
        for t in std::mem::take(&mut o.through).into_vec() {
            let Some((p, link)) = marked(&t) else {
                through.push(plain(&t, own));
                continue;
            };
            if projects.is_empty() {
                through.push(plain(&t, own));
            }
            for q in &projects {
                if *q == own {
                    through.push(link.to_string());
                    if p != own {
                        missing.push((p.to_string(), link.to_string()));
                    }
                } else {
                    through.push(qualified(q, link));
                }
            }
        }
        o.through = OneOrMany::Many(through);
    }
    ev.targets = OneOrMany::Many(targets.iter().map(|t| plain(t, own)).collect());
    missing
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
            links: Vec::new(),
        }]),
        severity: Some("off".into()),
    })
}
