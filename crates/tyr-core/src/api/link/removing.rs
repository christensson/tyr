//! The links that `unlink` removes: every pair of a source and a target it names has one,
//! or nothing is written, and the refusal names the pairs without. With a query for the
//! sources each target has one, and the items without are counted.

use crate::api::{Workspace, command_word, operands};
use crate::edit::{Change, FilesPlan};
use crate::graph::{ItemRef, World};
use crate::linktext::{by_id, by_key};
use crate::scan::{Item, Link, canonical_id};
use crate::{Error, Result, err};

/// The name of an item in a message, and the word for it in a command.
type Word = (String, String);

/// An item and the word for it in a command.
type Source = (usize, String);

/// How many pairs and commands a refusal gives before it only counts the others.
const NAMED: usize = 10;

/// An item whose links are removed.
pub(super) struct Target<'a> {
    /// As the call names it.
    pub typed: &'a str,
    /// `None` when it is gone, or its project is: it is then named by the id that a link is
    /// written with.
    pub item: Option<ItemRef>,
    pub id: String,
    /// Only links written with one of these projects, or none, count among those that lead
    /// nowhere ([`Target::exact`]).
    pub projects: Option<Vec<Option<String>>>,
}

impl Target<'_> {
    /// The target for a write that names no single link of it (a query, or links pointed at
    /// another item): a link that leads nowhere is one to it only when it is written with its
    /// project. For one that is gone and named without a project that is this project, else
    /// the one project its links are written with; refused when there are several.
    pub fn exact(mut self, ws: &Workspace) -> Result<Self> {
        let w = ws.snapshot().world();
        let own = vec![None, w.ids[0].map(str::to_string)];
        let projects = match self.item {
            Some(r) if r.is_local() => own,
            Some(r) => vec![w.ids[r.project].map(str::to_string)],
            None => {
                let mut found: Vec<Option<String>> = (ws.project().items.iter())
                    .flat_map(|it| &it.links)
                    .filter(|l| written_as(l, self.typed))
                    .map(|l| l.project.clone())
                    .collect();
                found.sort();
                found.dedup();
                if found.iter().any(|p| own.contains(p)) {
                    own
                } else if found.len() > 1 {
                    let id = self.typed.rsplit(':').next().unwrap_or(self.typed);
                    let all: Vec<String> = (found.iter().flatten())
                        .map(|p| format!("{p}:{id}"))
                        .collect();
                    return Err(err!(
                        Ambiguous,
                        "'{}' is gone, and links lead to it in several projects; name one: {}",
                        self.typed,
                        all.join(", ")
                    ));
                } else {
                    found
                }
            }
        };
        self.projects = Some(projects);
        Ok(self)
    }

    /// The links of `it`, written in this project, to it, of `link_type` only when given:
    /// those that lead to it, by its id or by a key that `check --fix` would turn into the
    /// id. Without one, those that lead nowhere and are written as the call names it, or with
    /// its id.
    pub fn links<'i>(&self, w: &World, it: &'i Item, link_type: Option<&str>) -> Vec<&'i Link> {
        let leads = |l: &Link| match self.projects {
            Some(_) => leads_as_written(w, l),
            None => leads_to(w, l),
        };
        let of_type = || (it.links.iter()).filter(|l| link_type.is_none_or(|t| l.link_type == t));
        if let Some(r) = self.item {
            let to: Vec<&Link> = of_type().filter(|l| leads(l) == Some(r)).collect();
            if !to.is_empty() {
                return to;
            }
        }
        of_type()
            .filter(|l| l.target == self.id || written_as(l, self.typed))
            .filter(|l| self.item.is_none() || leads(l).is_none())
            .filter(|l| (self.projects.as_ref()).is_none_or(|all| all.contains(&l.project)))
            .collect()
    }

    /// `no link to R-1`: what item `f` has, and which types of links to it instead.
    pub fn missing(&self, ws: &Workspace, w: &World, f: usize, link_type: Option<&str>) -> String {
        let to = self.name(ws);
        let Some(lt) = link_type else {
            return format!("no link to {to}");
        };
        let mut has: Vec<&str> = (self.links(w, ws.item(f), None).iter())
            .map(|l| l.link_type.as_str())
            .collect();
        has.sort();
        has.dedup();
        match has.is_empty() {
            true => format!("no '{lt}' link to {to}"),
            false => format!("no '{lt}' link to {to} (it has: {})", has.join(", ")),
        }
    }

    /// Its name in a message.
    pub fn name(&self, ws: &Workspace) -> String {
        match self.item {
            Some(r) => name(ws, r, self.typed),
            None => self.typed.to_string(),
        }
    }
}

/// The item that link `l` of this project leads to: by its id, or by a key that `check --fix`
/// would turn into the id.
pub(in crate::api) fn leads_to(w: &World, l: &Link) -> Option<ItemRef> {
    by_id(w, 0, l).or_else(|| by_key(w, 0, l))
}

/// The item that link `l` leads to, as [`leads_to`], but never one of another project than the
/// link is written with: that project may only be unavailable.
pub(super) fn leads_as_written(w: &World, l: &Link) -> Option<ItemRef> {
    by_id(w, 0, l).or_else(|| {
        by_key(w, 0, l).filter(|r| l.project.is_none() || l.project.as_deref() == w.ids[r.project])
    })
}

/// Refuse a link type that neither the model has nor a link of this project.
pub(super) fn known_type(ws: &Workspace, link_type: Option<&str>) -> Result<()> {
    let written =
        |t: &str| (ws.project().items.iter()).any(|it| it.links.iter().any(|l| l.link_type == t));
    match link_type {
        Some(t) if !ws.project().model.has_link(t) && !written(t) => {
            Err(err!(InvalidInput, "unknown link type '{t}'"))
        }
        _ => Ok(()),
    }
}

/// Whether link `l` is written with `typed` as its target, or `PROJECT:TARGET` with the
/// project it names (its id, or the last part of it).
pub(super) fn written_as(l: &Link, typed: &str) -> bool {
    let target = canonical_id(&l.target);
    let project = l.project.as_deref();
    target == canonical_id(typed)
        || typed.trim().rsplit_once(':').is_some_and(|(p, rest)| {
            target == canonical_id(rest)
                && project.is_some_and(|q| q == p || q.rsplit('/').next() == Some(p))
        })
}

/// The changes that remove `links` of one item, and no other link of it.
pub(super) fn changes(links: &[&Link]) -> Vec<Change> {
    let mut written: Vec<_> = (links.iter())
        .map(|l| (&l.link_type, canonical_id(&l.target), &l.project))
        .collect();
    written.sort();
    written.dedup();
    (written.into_iter())
        .map(|(link_type, target, project)| Change::Unlink {
            link_type: Some(link_type.clone()),
            target,
            project: Some(project.clone()),
        })
        .collect()
}

/// The items `to` names, each once. One that is gone, or in a project that is not available,
/// is found by the id that a link of this project is written with. `from`: the words of the
/// sources, for the refusal of a link type among the targets.
pub(super) fn targets<'a>(
    ws: &Workspace,
    from: &[String],
    to: &'a [String],
) -> Result<Vec<Target<'a>>> {
    let mut out: Vec<Target> = Vec::new();
    for (k, typed) in to.iter().enumerate() {
        let t = match ws.resolve_named(typed) {
            Ok(r) => Target {
                typed,
                item: Some(r),
                id: ws.item_ref(r).id.clone(),
                projects: None,
            },
            Err(e) => {
                let id = canonical_id(typed);
                let written = |l: &Link| written_as(l, typed);
                if !(ws.project().items.iter()).any(|it| it.links.iter().any(written)) {
                    return Err(match ws.project().model.has_link(typed) && k > 0 {
                        true => type_between(ws, from, to, k).unwrap_or(e),
                        false => e,
                    });
                }
                Target {
                    typed,
                    item: None,
                    id,
                    projects: None,
                }
            }
        };
        if !out.iter().any(|o| o.item == t.item && o.id == t.id) {
            out.push(t);
        }
    }
    Ok(out)
}

/// `tyr unlink T-1 T-2 verifies R-1`: word `k` of the targets is a link type, meant for the
/// links of every item before it. Refused with the commands that remove these; `None` when
/// none of the items has such a link.
fn type_between(ws: &Workspace, from: &[String], to: &[String], k: usize) -> Option<Error> {
    let (lt, rest) = (&to[k], &to[k + 1..]);
    let after = targets(ws, &[], rest).ok().filter(|t| !t.is_empty())?;
    let w = ws.snapshot().world();
    let (has, without): (Vec<&String>, Vec<&String>) =
        (from.iter().chain(&to[..k])).partition(|word| {
            ws.resolve(word).is_ok_and(|i| {
                (after.iter()).all(|t| !t.links(&w, ws.item(i), Some(lt)).is_empty())
            })
        });
    let to: Vec<String> = rest.iter().map(|t| command_word(t)).collect();
    let each = (has.iter())
        .filter_map(|word| Some((ws.resolve(word).ok()?, command_word(word), to.clone())))
        .collect();
    let commands = commands(ws, Some(lt), each);
    (!commands.is_empty()).then(|| {
        err!(
            InvalidInput,
            "nothing was changed: '{lt}' is a link type, and stands after the one item whose \
             links are removed: {}{}",
            some(commands),
            match without.is_empty() {
                true => String::new(),
                false => format!(
                    "; without such a link: {}",
                    some(without.into_iter().cloned().collect())
                ),
            }
        )
    })
}

/// The commands that remove the links of `each` item, as a command names it, to the targets
/// beside it: one for all that lose the same, where a query finds each of them.
fn commands(
    ws: &Workspace,
    link_type: Option<&str>,
    each: Vec<(usize, String, Vec<String>)>,
) -> Vec<String> {
    let mut together: Vec<(Vec<Source>, Vec<String>)> = Vec::new();
    for (i, word, to) in each {
        match together.iter_mut().find(|(_, t)| *t == to) {
            Some((from, _)) => from.push((i, word)),
            None => together.push((vec![(i, word)], to)),
        }
    }
    let lt = link_type.map(command_word);
    let unlink = |from: Option<&String>, query: &str, to: &[String]| {
        let words: Vec<&String> = from.into_iter().chain(&lt).chain(to).collect();
        format!("`tyr unlink {query}{}`", operands(&words))
    };
    // A query names an item by its key, which another may have too.
    let key = |i: usize| {
        let (project, it) = (ws.project(), ws.item(i));
        let key = crate::graph::key_or_short(project, it);
        // A query leaves out an obsolete item.
        if it.obsolete {
            return None;
        }
        (key == crate::graph::unique_name(project, ws.graph(), it)).then(|| format!("{key:?}"))
    };
    (together.iter())
        .flat_map(|(from, to)| {
            let keys: Option<Vec<String>> = from.iter().map(|(i, _)| key(*i)).collect();
            match keys.filter(|keys| keys.len() > 1) {
                Some(keys) => {
                    let query = command_word(&format!("key in [{}]", keys.join(", ")));
                    vec![unlink(None, &format!("--query {query} "), to)]
                }
                None => (from.iter())
                    .map(|(_, word)| unlink(Some(word), "", to))
                    .collect(),
            }
        })
        .collect()
}

/// Item `r` as a message names it to someone who called it `typed`: by its key, else as they
/// did, a whole id cut to the short one. Never by an id they did not write.
fn name(ws: &Workspace, r: ItemRef, typed: &str) -> String {
    let w = ws.snapshot().world();
    let it = w.item(r);
    let key = (w.member(r.project))
        .map(|m| crate::graph::unique_name(m.project, m.graph, it))
        .filter(|n| n != it.short_id());
    match (key, w.ids[r.project].filter(|_| !r.is_local())) {
        (Some(key), Some(project)) => format!("{project}:{key}"),
        (Some(key), None) => key,
        (None, _) if canonical_id(typed) == it.id => it.short_id().to_string(),
        (None, _) => typed.to_string(),
    }
}

/// What a call to remove links names: the items they are written in, with the words that
/// name them, and the targets.
pub(super) struct Named<'a> {
    pub from: &'a [usize],
    pub words: &'a [String],
    pub to: &'a [Target<'a>],
    pub link_type: Option<&'a str>,
}

impl Named<'_> {
    /// Refused when a pair has no such link, with the pairs, and with the commands that were
    /// meant where the links are written in what stands among the targets.
    pub fn all_linked(&self, ws: &Workspace) -> Result<()> {
        let w = ws.snapshot().world();
        let missing: Vec<(usize, &Target)> = (self.from.iter())
            .flat_map(|&f| self.to.iter().map(move |t| (f, t)))
            .filter(|(f, t)| t.links(&w, ws.item(*f), self.link_type).is_empty())
            .collect();
        if missing.is_empty() {
            return Ok(());
        }
        let pairs: Vec<String> = (missing.iter().take(NAMED))
            .map(|(f, t)| self.no_link(ws, &w, *f, t))
            .collect();
        let more = match missing.len().saturating_sub(NAMED) {
            0 => String::new(),
            n => format!("; and {n} more"),
        };
        let first = match self.from.len() * self.to.len() {
            1 => "",
            _ => "nothing was changed: ",
        };
        Err(err!(
            NotFound,
            "{first}{}{more}{}",
            pairs.join("; "),
            self.meant(ws, &w, &missing).unwrap_or_default()
        ))
    }

    /// For the sources of a query, of which some may have no such link: refused when none of
    /// them has one to a target, which was then not the one meant.
    pub fn each_found(&self, ws: &Workspace) -> Result<()> {
        let w = ws.snapshot().world();
        let none: Vec<String> = (self.to.iter())
            .filter(|t| {
                (self.from.iter()).all(|&f| t.links(&w, ws.item(f), self.link_type).is_empty())
            })
            .map(|t| t.name(ws))
            .collect();
        if none.is_empty() {
            return Ok(());
        }
        let lt = self.link_type.map_or(String::new(), |t| format!("'{t}' "));
        Err(err!(
            NotFound,
            "nothing was changed: none of the items{} has a {lt}link to {}",
            match self.words {
                [] => format!(" the query finds ({})", self.from.len()),
                words => format!(" ({})", words.len()),
            },
            none.join(", ")
        ))
    }

    /// `T-1 has no link to R-1`, and which types of links it has to it instead.
    fn no_link(&self, ws: &Workspace, w: &World, f: usize, t: &Target) -> String {
        let from = name(ws, ItemRef::local(f), self.word(ws, f));
        format!("{from} has {}", t.missing(ws, w, f, self.link_type))
    }

    /// The word that names item `f`.
    fn word(&self, ws: &Workspace, f: usize) -> &str {
        (self.words.iter())
            .find(|word| ws.resolve(word).is_ok_and(|i| i == f))
            .map_or("", String::as_str)
    }

    /// `tyr unlink T-1 T-2 R-1` meant as both tests' link to R-1, and `tyr unlink R-1 T-1`
    /// as the link that T-1 has to R-1: the targets without a link that have one themselves,
    /// to the other targets or else to a source, and the commands that remove these.
    fn meant(&self, ws: &Workspace, w: &World, missing: &[(usize, &Target)]) -> Option<String> {
        let has = |i: usize, t: &Target| !t.links(w, ws.item(i), self.link_type).is_empty();
        let local = |t: &Target| t.item.filter(|r| r.is_local()).map(|r| r.item);
        // Those of this project, each once, that are not among the sources too.
        let mut others: Vec<(usize, &Target)> = Vec::new();
        for (_, t) in missing {
            if let Some(i) = local(t)
                && !self.from.contains(&i)
                && !others.iter().any(|(o, _)| *o == i)
            {
                others.push((i, t));
            }
        }
        // The targets that hold no such link to another one: what was meant to lose links.
        let ends: Vec<&Target> = (self.to.iter())
            .filter(|t| local(t).is_none_or(|i| !self.to.iter().any(|o| has(i, o))))
            .collect();
        let sources: Vec<Target> = (self.from.iter())
            .map(|&f| Target {
                typed: self.word(ws, f),
                item: Some(ItemRef::local(f)),
                id: ws.item(f).id.clone(),
                projects: None,
            })
            .collect();
        let linked = |i: usize, to: &[&Target]| -> Vec<Word> {
            (to.iter().filter(|t| has(i, t)))
                .map(|t| (t.name(ws), command_word(t.typed)))
                .collect()
        };
        let both = |to: &[&Target]| -> Vec<(String, Vec<Word>, (usize, String))> {
            (others.iter())
                .map(|(i, o)| (o.name(ws), linked(*i, to), (*i, command_word(o.typed))))
                .filter(|(_, to, _)| !to.is_empty())
                .collect()
        };
        let mut found = both(&ends);
        let mut each: Vec<(usize, String, Vec<String>)> = Vec::new();
        let mut unlink = |(i, word): (usize, String), to: &[Word]| {
            each.push((i, word, to.iter().map(|(_, word)| word.clone()).collect()));
        };
        if found.is_empty() {
            found = both(&sources.iter().collect::<Vec<_>>());
        } else {
            // The links that the sources named do have go with their own command.
            let all: Vec<&Target> = self.to.iter().collect();
            for (&f, source) in self.from.iter().zip(&sources) {
                let has = linked(f, &all);
                if !has.is_empty() {
                    unlink((f, command_word(source.typed)), &has);
                }
            }
        }
        let mut says: Vec<(Vec<String>, String)> = Vec::new();
        for (name, to, word) in found {
            unlink(word, &to);
            let to: Vec<String> = to.into_iter().map(|(name, _)| name).collect();
            let to = some(to);
            match says.iter_mut().find(|(_, t)| *t == to) {
                Some((names, _)) => names.push(name),
                None => says.push((vec![name], to)),
            }
        }
        if says.is_empty() {
            return None;
        }
        let says: Vec<String> = (says.into_iter())
            .map(|(names, to)| {
                let links = if names.len() == 1 { "links" } else { "link" };
                format!("{} {links} to {to}", some(names))
            })
            .collect();
        Some(format!(
            "; but {}. If that was meant: {}",
            some(says),
            some(commands(ws, self.link_type, each))
        ))
    }
}

/// The first of `all`, and how many more there are.
fn some(mut all: Vec<String>) -> String {
    let more = all.len().saturating_sub(NAMED);
    all.truncate(NAMED);
    match more {
        0 => all.join(", "),
        n => format!("{} and {n} more", all.join(", ")),
    }
}

/// Refused when `files` do not take out just the `links` that were looked at: another
/// program changed a file since the project was read.
pub(super) fn as_looked_at(files: &FilesPlan, links: usize) -> Result<()> {
    match files.changed() == links {
        true => Ok(()),
        false => Err(err!(
            Conflict,
            "nothing was changed: a file changed since it was read, and has other links now; \
             try again"
        )),
    }
}

#[cfg(test)]
mod tests {
    use crate::ErrorKind;
    use crate::api::link::{LinkOutput, UnlinkArgs, run_unlink};
    use crate::api::{Access, Workspace};

    /// <tyr-item id="bd036bf0-e700-4ebb-ac33-dfb2b0878db7" type="unittest">
    /// Removing the links of many items in two files: with one pair missing nothing is written
    /// in either file and the pair is named, with more than ten the first ten and how many
    /// more; with all there each goes. A link that another program took out since the project
    /// was read is an error, not a link removed.
    /// <tyr-link type="verifies" target="7672280c-7dd3-4aa8-a2e2-07c7232f103c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_items_lose_all_their_links_or_none() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        let model = concat!(
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n",
            "  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
            "links:\n  - {name: refines}\n"
        );
        std::fs::write(p.join("tyr-model.yaml"), model).unwrap();
        let id = |n: usize| format!("{n:08x}-0000-4000-8000-0000000000aa");
        let item = |n: usize, to: Option<usize>| {
            let link = to.map_or(String::new(), |t| {
                format!("<tyr-link type=\"refines\" target=\"{}\"/>\n", id(t))
            });
            format!(
                "<tyr-item id=\"{}\" type=\"req\" key=\"R-{n}\">\n\nText.\n\n{link}</tyr-item>\n\n",
                id(n)
            )
        };
        let a = item(1, None) + &item(2, Some(1)) + &item(3, Some(1));
        let b: String = (4..=15).map(|n| item(n, (n == 4).then_some(1))).collect();
        std::fs::write(p.join("a.md"), &a).unwrap();
        std::fs::write(p.join("b.md"), &b).unwrap();
        let mut ws = Workspace::open(p, Access::ReadWrite).unwrap();
        let mut unlink = |from: &[usize]| {
            let args = UnlinkArgs {
                from: from.iter().map(|n| format!("R-{n}")).collect(),
                to: vec!["R-1".into()],
                ..Default::default()
            };
            run_unlink(&mut ws, &args)
        };
        let read = |f: &str| std::fs::read_to_string(p.join(f)).unwrap();

        let e = unlink(&[2, 3, 4, 5]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::NotFound);
        assert_eq!(e.message, "nothing was changed: R-5 has no link to R-1");
        let e = unlink(&(2..=15).collect::<Vec<_>>()).unwrap_err().message;
        assert!(e.ends_with("; R-14 has no link to R-1; and 1 more"), "{e}");
        assert!(read("a.md") == a && read("b.md") == b);

        match unlink(&[2, 4]).unwrap() {
            LinkOutput::Many(r) => {
                assert_eq!((r.links, r.items, r.files, r.unchanged), (2, 2, 2, 0));
            }
            LinkOutput::One(r) => panic!("{r:?}"),
        }
        assert!(!read("b.md").contains("tyr-link"));

        // Taken out by another program since the project was read.
        let now = item(1, None) + &item(2, None) + &item(3, None);
        std::fs::write(p.join("a.md"), &now).unwrap();
        let e = unlink(&[3]).unwrap_err();
        assert_eq!(e.kind, ErrorKind::Conflict);
        assert!(
            e.message.contains("a file changed since it was read"),
            "{e}"
        );
        assert_eq!(read("a.md"), now);
    }
}
