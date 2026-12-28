//! The links that `unlink` removes: every pair of a source and a target it names has one,
//! or nothing is written, and the refusal names the pairs without.

use crate::api::{Workspace, command_word};
use crate::graph::{ItemRef, World};
use crate::scan::{Item, Link, canonical_id};
use crate::{Error, Result, err};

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
}

impl Target<'_> {
    /// Whether `l`, a link written in this project, leads to it: by its id, or by its key,
    /// which `check --fix` would turn into the id.
    fn meant_by(&self, w: &World, l: &Link) -> bool {
        l.target == self.id
            || match self.item {
                Some(r) => crate::linktext::by_key(w, 0, l) == Some(r),
                None => canonical_id(&l.target) == self.id,
            }
    }

    /// The links of `it` to it, of `link_type` only when given.
    pub fn links<'i>(&self, w: &World, it: &'i Item, link_type: Option<&str>) -> Vec<&'i Link> {
        (it.links.iter())
            .filter(|l| link_type.is_none_or(|t| l.link_type == t) && self.meant_by(w, l))
            .collect()
    }

    /// The changes that remove `links`, which lead to it.
    pub fn changes(links: &[&Link], link_type: Option<&str>) -> Vec<crate::edit::Change> {
        let mut written: Vec<String> = links.iter().map(|l| canonical_id(&l.target)).collect();
        written.sort();
        written.dedup();
        (written.into_iter())
            .map(|target| crate::edit::Change::Unlink {
                link_type: link_type.map(str::to_string),
                target,
            })
            .collect()
    }

    /// Its name in a message.
    fn name(&self, ws: &Workspace) -> String {
        match self.item {
            Some(r) => name(ws, r, self.typed),
            None => self.typed.to_string(),
        }
    }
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
            },
            Err(e) => {
                let id = canonical_id(typed);
                let written = |l: &Link| canonical_id(&l.target) == id;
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
    let words: Vec<String> = rest.iter().map(|t| command_word(t)).collect();
    let commands: Vec<String> = (from.iter().chain(&to[..k]))
        .filter(|word| {
            ws.resolve(word).is_ok_and(|i| {
                (after.iter()).all(|t| !t.links(&w, ws.item(i), Some(lt)).is_empty())
            })
        })
        .map(|word| {
            let (word, lt) = (command_word(word), command_word(lt));
            format!("`tyr unlink {word} {lt} {}`", words.join(" "))
        })
        .collect();
    (!commands.is_empty()).then(|| {
        err!(
            InvalidInput,
            "nothing was changed: '{lt}' is a link type, and stands after the one item whose \
             links are removed: {}",
            some(commands)
        )
    })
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

    /// `T-1 has no link to R-1`, and which types of links it has to it instead.
    fn no_link(&self, ws: &Workspace, w: &World, f: usize, t: &Target) -> String {
        let (from, to) = (name(ws, ItemRef::local(f), self.word(ws, f)), t.name(ws));
        let Some(lt) = self.link_type else {
            return format!("{from} has no link to {to}");
        };
        let mut has: Vec<&str> = (t.links(w, ws.item(f), None).iter())
            .map(|l| l.link_type.as_str())
            .collect();
        has.dedup();
        match has.is_empty() {
            true => format!("{from} has no '{lt}' link to {to}"),
            false => format!(
                "{from} has no '{lt}' link to {to} (it has: {})",
                has.join(", ")
            ),
        }
    }

    /// The word that names item `f`.
    fn word(&self, ws: &Workspace, f: usize) -> &str {
        (self.words.iter())
            .find(|word| ws.resolve(word).is_ok_and(|i| i == f))
            .map_or("", String::as_str)
    }

    /// `tyr unlink T-1 T-2 R-1` meant as both tests' link to R-1, and `tyr unlink R-1 T-1`
    /// as the link that T-1 has to R-1: the targets without a link that have one themselves,
    /// to the last target or else to a source, and the commands that remove these.
    fn meant(&self, ws: &Workspace, w: &World, missing: &[(usize, &Target)]) -> Option<String> {
        let lt = (self.link_type).map_or(String::new(), |t| format!("{} ", command_word(t)));
        let unlink = |from: &str, to: &str| format!("`tyr unlink {} {lt}{to}`", command_word(from));
        let last = self.to.last()?;
        // Those of this project, each once, that are not among the sources too.
        let mut others: Vec<(usize, &Target)> = Vec::new();
        for (_, t) in missing {
            if let Some(r) = t.item.filter(|r| r.is_local())
                && !self.from.contains(&r.item)
                && !others.iter().any(|(i, _)| *i == r.item)
            {
                others.push((r.item, t));
            }
        }
        let linked = |t: &Target| -> Vec<&Target> {
            (others.iter())
                .filter(|(i, _)| !t.links(w, ws.item(*i), self.link_type).is_empty())
                .map(|(_, o)| *o)
                .collect()
        };
        let mut commands: Vec<String> = Vec::new();
        let to_last = linked(last);
        let (sources, to) = if to_last.is_empty() {
            (self.from.iter()).find_map(|&f| {
                let word = self.word(ws, f);
                let source = Target {
                    typed: word,
                    item: Some(ItemRef::local(f)),
                    id: ws.item(f).id.clone(),
                };
                let found = linked(&source);
                (!found.is_empty()).then_some((found, source))
            })?
        } else {
            // The links that the sources named do have go with their own command.
            for &f in self.from {
                let has: Vec<String> = (self.to.iter())
                    .filter(|t| !t.links(w, ws.item(f), self.link_type).is_empty())
                    .map(|t| command_word(t.typed))
                    .collect();
                if !has.is_empty() {
                    commands.push(unlink(self.word(ws, f), &has.join(" ")));
                }
            }
            let last = Target {
                typed: last.typed,
                item: last.item,
                id: last.id.clone(),
            };
            (to_last, last)
        };
        commands.extend((sources.iter()).map(|t| unlink(t.typed, &command_word(to.typed))));
        let links = if sources.len() == 1 { "links" } else { "link" };
        Some(format!(
            "; but {} {links} to {}: {}",
            some(sources.iter().map(|t| t.name(ws)).collect()),
            to.name(ws),
            some(commands)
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

/// The refusal of a link that was there when the project was read and is not in its file now.
pub(super) fn gone_since(ws: &Workspace, f: usize, typed: &str, t: &Target) -> Error {
    err!(
        Conflict,
        "{} no longer has a link to {}: its file changed since it was read",
        name(ws, ItemRef::local(f), typed),
        t.name(ws)
    )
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
            e.message.starts_with("R-3 no longer has a link to R-1"),
            "{e}"
        );
        assert_eq!(read("a.md"), now);
    }
}
