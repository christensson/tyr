//! Links into the opened project's items written in the projects that use it, and which of
//! them meet its required links (ADR 0048). The only place that decides it: `check`,
//! `coverage`, `info`, `report`, both UIs and `tyr events` ask here.
//!
//! A product owns requirements that the projects using it satisfy, each in files of its
//! own. Such a link counts when the project is a loaded one that the opened model lists
//! itself, when its link type and the item type it is written on are the very ones of the
//! opened model, by where they are defined and never by name alone, and when the item is
//! neither obsolete nor one whose links its own project refuses. Any doubt counts nothing:
//! a requirement wrongly shown as covered is the error to avoid.

use std::collections::BTreeSet;

use crate::graph::{ItemRef, World};
use crate::model::Model;
use crate::model::shared::{Kind, Taken};

/// Whether a link of a type between two item types counts for a rule: its name, the type it
/// is from and the type it is to, as the opened model names them.
pub type Counts<'c> = &'c dyn Fn(&str, &str, &str) -> bool;

/// The projects the opened model lists itself under `externals`: the only ones whose items
/// its own may name, and the only ones it may show anything of. A project one of those
/// lists is loaded too, but is no business of this one.
#[derive(Debug, Default)]
pub struct Listed<'a> {
    /// The project whose model lists them.
    home: usize,
    /// Those that are loaded, by their place in the world.
    pub loaded: BTreeSet<usize>,
    /// The ids of those that are not available.
    pub unavailable: Vec<&'a str>,
}

impl<'a> Listed<'a> {
    pub fn new(w: &World<'a>) -> Listed<'a> {
        Listed::of(w, 0)
    }

    /// Those that the model of project `home` of the world lists.
    pub fn of(w: &World<'a>, home: usize) -> Listed<'a> {
        let mut out = Listed {
            home,
            ..Listed::default()
        };
        let Some(m) = w.member(home) else {
            return out;
        };
        let model = &m.project.model;
        for x in &model.externals {
            if Some(x.id.as_str()) == model.id.as_deref() {
                continue;
            }
            match w.index_of(&x.id).filter(|&k| w.member(k).is_some()) {
                Some(k) => {
                    out.loaded.insert(k);
                }
                None => out.unavailable.push(&x.id),
            }
        }
        out
    }

    /// The projects that a link between items of the projects `ks` may take its type from, for a
    /// rule or query of project `home`: these, and those that their models list; and the ids of
    /// those listed that are not available.
    pub fn around(w: &World<'a>, home: usize, ks: &[usize]) -> (BTreeSet<usize>, Vec<&'a str>) {
        let (mut loaded, mut missing) = (BTreeSet::new(), Vec::new());
        for k in std::iter::once(home).chain(ks.iter().copied()) {
            let of = Listed::of(w, k);
            loaded.insert(k);
            loaded.extend(of.loaded);
            for id in of.unavailable {
                if !missing.contains(&id) {
                    missing.push(id);
                }
            }
        }
        (loaded, missing)
    }

    /// Whether project `k` of the world is the one that lists them or a listed one.
    pub fn sees(&self, k: usize) -> bool {
        k == self.home || self.loaded.contains(&k)
    }

    /// Whether the project with this id is listed, loaded or not.
    pub fn names(&self, w: &World, id: &str) -> bool {
        self.unavailable.contains(&id) || w.index_of(id).is_some_and(|k| self.loaded.contains(&k))
    }
}

/// The ids of the projects that what is said of the project of `model` rests on, before any
/// item is looked at: those it lists, and those that a definition it takes comes through or
/// from. `of` gives the model of a project that is loaded. A project that another one lists
/// for reasons of its own, such as another customer of a product, is none of them.
pub fn rests_on<'m>(model: &'m Model, of: &dyn Fn(&str) -> Option<&'m Model>) -> BTreeSet<&'m str> {
    let mut out: BTreeSet<&str> = model.externals.iter().map(|x| x.id.as_str()).collect();
    let mut seen: BTreeSet<(&str, Kind, &str)> = BTreeSet::new();
    let mut open: Vec<&Taken> = model.taken.iter().collect();
    while let Some(t) = open.pop() {
        out.insert(&t.home);
        for p in t.through() {
            out.insert(p);
            if seen.insert((p, t.kind, &t.name))
                && let Some(m) = of(p)
            {
                open.extend(m.taken(t.kind, &t.name));
            }
        }
    }
    out.retain(|id| Some(*id) != model.id.as_deref());
    out
}

/// [`rests_on`] of the opened project of `w`.
pub fn rests_on_in<'a>(w: &World<'a>) -> BTreeSet<&'a str> {
    let of = |id: &str| Some(&w.member(w.index_of(id)?)?.project.model);
    rests_on(&w.own().project.model, &of)
}

/// The ids of the projects that a query of the opened project may look into, following links:
/// those its model lists, and those that a link written in it or in one of these leads into. A
/// link written anywhere else counts in no query ([`crate::query`]).
pub fn looked_into<'a>(w: &World<'a>) -> BTreeSet<&'a str> {
    let listed = Listed::new(w);
    let mut out: BTreeSet<&str> = listed.unavailable.iter().copied().collect();
    out.extend(listed.loaded.iter().filter_map(|&k| w.ids[k]));
    for m in (0..w.members.len())
        .filter(|&k| listed.sees(k))
        .filter_map(|k| w.member(k))
    {
        let links = m.project.items.iter().flat_map(|it| &it.links);
        out.extend(links.filter_map(|l| l.project.as_deref()));
    }
    out.retain(|id| Some(*id) != w.ids[0]);
    out
}

/// The functions of a query that follow links into another project than the one asked.
const ACROSS: [&str; 4] = ["reaches", "reached_by", "related", "linked_from"];

/// The ids of the projects that `queries` of the opened project, such as those of an exception,
/// may take their answers from: all it may look into ([`looked_into`]) where one follows links,
/// and those that the selections one asks for are of.
pub fn asked_by<'a, 'q>(
    w: &World<'a>,
    queries: impl Iterator<Item = &'q str>,
) -> BTreeSet<&'a str> {
    let mut used = BTreeSet::new();
    let mut across = false;
    for q in queries {
        across |= follows_links(q);
        if q.contains("selected") {
            across |= selections(w.own().project, q, &mut used);
        }
    }
    // Links count that are written here and in the projects listed: no other is looked into.
    if across {
        used.extend(looked_into(w));
    }
    used
}

/// Whether the query `q` calls a function that follows links.
fn follows_links(q: &str) -> bool {
    ACROSS.iter().any(|f| q.contains(f))
}

/// Add to `used` the projects that the selections which the query `q` asks for are of: those
/// their references and queries name. Whether one of their queries follows links.
fn selections<'a>(p: &'a crate::scan::Project, q: &str, used: &mut BTreeSet<&'a str>) -> bool {
    let names = crate::query::Query::compile(q).map(|q| q.selected_names());
    let selects = |ty: &str| match &names {
        Ok(names) => names.iter().any(|n| n.as_deref().is_none_or(|n| n == ty)),
        Err(_) => true,
    };
    let types = p.model.selection_types();
    let of_one = |item: Option<usize>| {
        item.map(|i| &p.items[i])
            .is_some_and(|it| types.contains(&it.item_type.as_str()) && selects(&it.item_type))
    };
    let refs = p.refs.iter().filter(|r| of_one(r.item));
    used.extend(refs.filter_map(|r| r.project.as_deref()));
    let mut across = false;
    for x in p.queries.iter().filter(|x| of_one(x.item)) {
        used.extend(x.spec.project.as_deref());
        across |= follows_links(&x.spec.q);
    }
    across
}

/// Where something may be that nobody can tell: `in a, b or c, which are not available (see
/// `tyr projects`)`. For every message about a listed project that is not available
/// ([`Listed::unavailable`]).
pub fn in_unavailable<P: AsRef<str>>(projects: &[P]) -> String {
    match projects {
        [] => String::new(),
        [p] => format!(
            "in {}, which is not available (see `tyr projects`)",
            p.as_ref()
        ),
        _ => format!(
            "in {}, which are not available (see `tyr projects`)",
            some_of(projects, "or")
        ),
    }
}

/// How many projects a sentence names: a product may list dozens.
const NAMED: usize = 3;

/// `projects` in a sentence, joined by `word`: `a, b or c`, and of many the first ones and
/// how many more: `a, b, c or 17 more`.
pub fn some_of<P: AsRef<str>>(projects: &[P], word: &str) -> String {
    let names: Vec<&str> = projects.iter().map(AsRef::as_ref).collect();
    match names.as_slice() {
        [] => String::new(),
        [p] => p.to_string(),
        // One more is named rather than counted.
        [first @ .., last] if names.len() <= NAMED + 1 => {
            format!("{} {word} {last}", first.join(", "))
        }
        _ => format!(
            "{} {word} {} more",
            names[..NAMED].join(", "),
            names.len() - NAMED
        ),
    }
}

/// The projects that may use the opened one: those its model lists under `externals`.
pub struct Users<'w, 'a> {
    w: &'w World<'a>,
    /// The listed projects that are loaded, by their place in the world.
    loaded: BTreeSet<usize>,
    /// The listed projects that are not available and may hold links into this one's items:
    /// an item that lacks its link here is missing it all the same, and the finding names
    /// them.
    pub unknown: Vec<&'a str>,
}

impl<'w, 'a> Users<'w, 'a> {
    pub fn new(w: &'w World<'a>) -> Users<'w, 'a> {
        // Without an id no other project can name this one.
        let listed = match w.own().project.model.id {
            Some(_) => Listed::new(w),
            None => Listed::default(),
        };
        Users {
            w,
            loaded: listed.loaded,
            unknown: listed.unavailable,
        }
    }

    /// The listed projects that do use this one, in the order of their ids: an item there links
    /// into one here, or their model takes a definition from this one. Being listed says
    /// nothing: a project lists also those it only takes from. Those of [`Users::unknown`] may
    /// use it too.
    pub fn using(&self) -> Vec<&'a str> {
        let own = self.w.ids[0];
        let linked: BTreeSet<usize> = (self.w.cross.incoming.iter())
            .filter(|(to, _)| to.project == 0)
            .flat_map(|(_, from)| from.iter().map(|(src, _)| src.project))
            .collect();
        let takes = |k: usize| {
            let Some(m) = self.w.member(k) else {
                return false;
            };
            let from = |t: &crate::model::shared::Taken| {
                own == Some(t.home.as_str()) || t.through().into_iter().any(|p| own == Some(p))
            };
            m.project.model.taken.iter().any(from)
        };
        let mut ids: Vec<&'a str> = (self.loaded.iter())
            .filter(|&&k| linked.contains(&k) || takes(k))
            .filter_map(|&k| self.w.ids[k])
            .collect();
        ids.sort_unstable();
        ids
    }

    /// The items of other projects whose links meet a rule for item `i` of this project,
    /// each once, in the order of the projects.
    pub fn linking(&self, i: usize, counts: Counts) -> Vec<ItemRef> {
        let mut out: Vec<ItemRef> = Vec::new();
        let to = ItemRef::local(i);
        for &(src, li) in self.w.cross.incoming.get(&to).into_iter().flatten() {
            if !out.contains(&src) && self.refused(src, li, to, counts).is_none() {
                out.push(src);
            }
        }
        out
    }

    /// Why the link `li` of `src`, in another project, into `to` of this one does not meet
    /// a rule, in words after "does not count: "; `None` when it does.
    fn refused(&self, src: ItemRef, li: usize, to: ItemRef, counts: Counts) -> Option<String> {
        let w = self.w;
        let model = &w.own().project.model;
        let (Some(m), Some(id)) = (w.member(src.project), w.ids[src.project]) else {
            return Some("its project is not loaded".into());
        };
        let theirs = &m.project.model;
        let from = w.item(src);
        let link = &from.links[li].link_type;
        if !self.loaded.contains(&src.project) {
            return Some("this project's model does not list its project".into());
        }
        for (kind, name) in [(Kind::Link, link), (Kind::Item, &from.item_type)] {
            if !same(model, theirs, kind, name) {
                return Some(format!(
                    "the {} '{name}' there is not this project's, which `uses:` takes",
                    kind.word()
                ));
            }
        }
        if !has_added_fields(model, theirs, &from.item_type) {
            return Some(format!(
                "the item type '{}' there lacks a field this model adds to it",
                from.item_type
            ));
        }
        if from.obsolete {
            return Some("it is obsolete".into());
        }
        // Faults of the item that leave open which item it is, or whether it may have the
        // link; every other one is for its own project's check, as here.
        let valid_id = (from.raw_id.as_deref())
            .is_some_and(|raw| uuid::Uuid::parse_str(raw.trim()).is_ok())
            && !m.graph.is_copy(src.item);
        let target = w.type_name(to, src.project);
        let allowed = (theirs.links.iter())
            .any(|r| r.name == *link && r.allows_from(&from.item_type) && r.allows_to(&target));
        if !valid_id || !allowed {
            return Some(format!(
                "it has an error there (`tyr --project {id} check`)"
            ));
        }
        (!counts(link, &from.item_type, &w.item(to).item_type))
            .then(|| "no rule of this model allows it".into())
    }

    /// Links into item `i` of a name that meets the rule there (`meets`: the link's name and
    /// the target's type) and that do not count, for a message: each source once, with the
    /// reason. Of a project that the model does not list nothing is said.
    pub fn not_counted(
        &self,
        i: usize,
        meets: &dyn Fn(&str, &str) -> bool,
        counts: Counts,
    ) -> Vec<(ItemRef, String)> {
        let to = ItemRef::local(i);
        let mut out: Vec<(ItemRef, String)> = Vec::new();
        for &(src, li) in self.w.cross.incoming.get(&to).into_iter().flatten() {
            let link = &self.w.item(src).links[li].link_type;
            if !self.loaded.contains(&src.project)
                || !meets(link, &self.w.item(to).item_type)
                || out.iter().any(|(s, _)| *s == src)
            {
                continue;
            }
            if let Some(why) = self.refused(src, li, to, counts) {
                out.push((src, why));
            }
        }
        out
    }
}

/// Whether `name` is one definition in both models: the same project defines it.
fn same(own: &Model, theirs: &Model, kind: Kind, name: &str) -> bool {
    let home = home(own, kind, name);
    home.is_some() && home == self::home(theirs, kind, name)
}

/// Whether an item type both models take has in `theirs` the fields `own` adds to it: without
/// them its items are not what this model asks of its own.
fn has_added_fields(own: &Model, theirs: &Model, name: &str) -> bool {
    let Some(t) = own.taken(Kind::Item, name) else {
        return true;
    };
    let field = |m: &Model, f: &str| {
        let f = m.item_type(name)?.field(f)?;
        Some((f.kind.describe(), f.required))
    };
    (t.fields_added.iter()).all(|f| field(own, f) == field(theirs, f))
}

/// The project that defines `kind` `name` of `model`: the one it is taken from, in the end,
/// else its own.
fn home<'m>(model: &'m Model, kind: Kind, name: &str) -> Option<&'m str> {
    if let Some(t) = model.taken(kind, name) {
        return Some(&t.home);
    }
    let defined = match kind {
        Kind::Item => model.item_type(name).is_some(),
        Kind::Link => model.has_link(name),
        _ => false,
    };
    model.id.as_deref().filter(|_| defined)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use crate::api::{Access, Workspace};

    const ID: &str = "0000-4000-8000-000000000001";

    /// What covers the product's one requirement by the rules of `product`, and the names of
    /// the projects not available that may hold a missing link, with `user` as the model of
    /// the project `u`, whose item of type `req` links to it.
    fn counted(top: &Path, product: &str, user: &str) -> (Vec<(String, usize)>, Vec<String>) {
        let write = |p: &str, text: &str| {
            let p = top.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("p/tyr-model.yaml", product);
        write(
            "p/p.md",
            &format!("<tyr-item id=\"aaaaaaaa-{ID}\" type=\"need\">\nN\n</tyr-item>\n"),
        );
        write("u/tyr-model.yaml", user);
        write(
            "u/r.md",
            &format!(
                "<tyr-item id=\"bbbbbbbb-{ID}\" type=\"req\">\nR\n<tyr-link type=\"meets\" project=\"p\" target=\"aaaaaaaa-{ID}\"/>\n</tyr-item>\n"
            ),
        );
        let ws = Workspace::open(&top.join("p"), Access::ReadOnly).unwrap();
        let c = crate::check::coverage(&ws.snapshot().world());
        (c[0].covered_from.clone(), c[0].may_be_in.clone())
    }

    /// <tyr-item id="1c2a9140-4e1b-4809-88b5-5a0b5e755347" type="unittest">
    /// A sentence about projects that are not available names up to four of them, and of more
    /// the first three with how many more there are.
    /// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_sentence_names_a_few_projects() {
        let all: Vec<String> = (1..=20).map(|i| format!("v{i}")).collect();
        let said = |n: usize| super::in_unavailable(&all[..n]);
        let end = ", which are not available (see `tyr projects`)";
        assert_eq!(
            said(1),
            "in v1, which is not available (see `tyr projects`)"
        );
        assert_eq!(said(2), format!("in v1 or v2{end}"));
        assert_eq!(said(4), format!("in v1, v2, v3 or v4{end}"));
        assert_eq!(said(20), format!("in v1, v2, v3 or 17 more{end}"));
        assert_eq!(
            crate::api::coverage::may_be_in_line(&all).unwrap(),
            "missing links may be in v1, v2, v3 and 17 more (not available)"
        );
    }

    /// <tyr-item id="4766e116-3910-4c2c-9ba6-ce1a630235e0" type="unittest">
    /// A link from another project counts when its link type and item type are this model's
    /// by where they are defined: taken from it, from it through a third project, or by both
    /// from the same one. With either type the other project's own, of the same name, or taken
    /// from elsewhere, it does not, nor where this model adds a field to the type that the
    /// other project's lacks, nor when only a third project lists the other one. A listed
    /// project that is not available is named for an item without the link, which is
    /// missing it all the same, also where a rule here links into that project.
    /// <tyr-link type="verifies" target="f5a19bae-7fb4-4622-81e0-5bdbfb06f992"></tyr-link>
    /// <tyr-link type="verifies" target="9c76c9c8-6477-4789-acdc-577ff77c0ba0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn links_of_the_same_definition_count() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let write = |p: &str, text: &str| {
            std::fs::create_dir_all(top.join(p).parent().unwrap()).unwrap();
            std::fs::write(top.join(p), text).unwrap();
        };
        let files = "files:\n  - {name: markdown, tags: hidden}\n";
        let types = "items:\n  - name: need\n  - name: req\n";
        let rule = "links:\n  - {name: meets, from: req, to: need, require_incoming: true}\n";
        let product = |ext: &str| format!("id: p\nexternals:\n{ext}{files}{types}{rule}");
        let user = |uses: &str, more: &str| {
            format!("id: u\nexternals:\n  - {{id: p, path: ../p{uses}}}\n{more}{files}")
        };
        let lists = "  - {id: u, path: ../u}\n";
        let yes = vec![("u".to_string(), 1)];
        let own_link = "links:\n  - {name: meets, from: req, to: 'p:need'}\n";

        let both = user(", uses: {items: [req], links: [meets]}", "");
        assert_eq!(counted(&top, &product(lists), &both), (yes.clone(), vec![]));
        // Only one of the two is the product's, or none.
        let item_only = user(", uses: {items: [req]}", "") + own_link;
        assert_eq!(counted(&top, &product(lists), &item_only).0, []);
        let none = user("", "") + "items:\n  - name: req\n" + own_link;
        assert_eq!(counted(&top, &product(lists), &none).0, []);
        // Through a third project that takes them in turn.
        write(
            "m/tyr-model.yaml",
            &format!(
                "id: m\nexternals:\n  - {{id: p, path: ../p, uses: {{items: [req], links: [meets]}}}}\n{files}"
            ),
        );
        let through = user(
            "",
            "  - {id: m, path: ../m, uses: {items: [req], links: [meets]}}\n",
        );
        assert_eq!(counted(&top, &product(lists), &through).0, yes);
        // Listed by a third project only.
        write(
            "m/tyr-model.yaml",
            &format!("id: m\nexternals:\n{lists}{files}items:\n  - name: note\n"),
        );
        let by_m = product("  - {id: m, path: ../m}\n");
        assert_eq!(counted(&top, &by_m, &both), (vec![], vec![]));
        // Both take them from the same project.
        write(
            "base/tyr-model.yaml",
            &format!("id: base\n{files}{types}{rule}"),
        );
        let from_base =
            "  - {id: base, path: ../base, uses: {items: [need, req], links: [meets]}}\n";
        let taking = format!("id: p\nexternals:\n{lists}{from_base}{files}");
        let shared = user("", from_base) + "links:\n  - {name: meets, from: req, to: 'p:need'}\n";
        assert_eq!(counted(&top, &taking, &shared).0, yes);
        // A field the product adds to the type, which the other project's lacks.
        let adds = taking
            .replace("items: [need, req]", "items: [need]")
            .replace(files, &format!("{files}items:\n  - {{name: req, from: base, fields: [{{name: level, type: string, required: true}}]}}\n"));
        assert_eq!(counted(&top, &adds, &shared), (vec![], vec![]));
        // The product's own types, where the other project has them from elsewhere.
        assert_eq!(counted(&top, &product(lists), &shared).0, []);

        // Not available: named, also where a rule here links into it.
        let gone = "  - {id: away, path: ../away}\n";
        let named = product(gone) + "  - {name: cites, from: need, to: 'away:clause'}\n";
        for model in [product(gone), named] {
            assert_eq!(
                counted(&top, &model, &none),
                (vec![], vec!["away".to_string()])
            );
        }
        // Not where nothing lacks the link.
        let some = product(&format!("{gone}{lists}"));
        assert_eq!(counted(&top, &some, &both), (yes, vec![]));
    }

    /// <tyr-item id="1eb74044-3aa4-48e7-b4f7-76853c204af8" type="unittest">
    /// A project uses this one when an item there links to one here, by any link type, or when it
    /// takes a definition from here, also through a third project; a listed project that does
    /// neither does not, nor one this project uses, nor one that only a third project lists.
    /// <tyr-link type="verifies" target="f06a8896-306a-471e-86b4-f2b4ebff6a90"></tyr-link>
    /// </tyr-item>
    #[test]
    fn being_listed_is_not_using() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let files = "files:\n  - {name: markdown, tags: hidden}\n";
        let types = "field_types:\n  - {name: level, type: enum, values: [low, high]}\nitems:\n  - name: need\n";
        let ext = |ids: &[&str]| -> String {
            let list = ids
                .iter()
                .map(|i| format!("  - {{id: {i}, path: ../{i}}}\n"));
            format!("externals:\n{}", list.collect::<String>())
        };
        let takes = "externals:\n  - {id: p, path: ../p, uses: {field_types: [level]}}\n";
        let link = |to: &str| {
            format!(
                "<tyr-item id=\"cccccccc-{ID}\" type=\"need\">\nN\n<tyr-link type=\"see\" project=\"{to}\" target=\"aaaaaaaa-{ID}\"/>\n</tyr-item>\n"
            )
        };
        let see = |to: &str| format!("links:\n  - {{name: see, from: need, to: '{to}:need'}}\n");
        let through = "externals:\n  - {id: taker, path: ../taker, uses: {field_types: [level]}}\n  - {id: p, path: ../p}\n";
        for (id, model, text) in [
            (
                "p",
                ext(&["linker", "taker", "through", "idle", "used", "away"]) + types + &see("used"),
                format!(
                    "<tyr-item id=\"aaaaaaaa-{ID}\" type=\"need\">\nN\n</tyr-item>\n\n{}",
                    link("used")
                ),
            ),
            ("linker", ext(&["p"]) + types + &see("p"), link("p")),
            (
                "taker",
                format!("{takes}items: [{{name: x}}]\n"),
                String::new(),
            ),
            (
                "through",
                format!("{through}items: [{{name: x}}]\n"),
                String::new(),
            ),
            ("idle", ext(&["p", "far"]) + types, String::new()),
            (
                "used",
                types.to_string(),
                format!("<tyr-item id=\"aaaaaaaa-{ID}\" type=\"need\">\nN\n</tyr-item>\n"),
            ),
            ("far", ext(&["p"]) + types + &see("p"), link("p")),
        ] {
            std::fs::create_dir_all(top.join(id)).unwrap();
            let model = format!("id: {id}\n{files}{model}");
            std::fs::write(top.join(id).join("tyr-model.yaml"), model).unwrap();
            std::fs::write(top.join(id).join("a.md"), text).unwrap();
        }
        let ws = Workspace::open(&top.join("p"), Access::ReadOnly).unwrap();
        let world = ws.snapshot().world();
        let users = super::Users::new(&world);
        assert_eq!(users.unknown, ["away"]);
        assert_eq!(users.using(), ["linker", "taker", "through"]);
    }

    /// A family below a directory: `app` lists the product `lib` and `part`; `lib` lists its
    /// customers `app` and `other` and its own supplier `sup`. Each uses `lib`'s requirements:
    /// `app` R1, `other` R2, `part` R3; `lib`'s R3 needs `sup`'s S1.
    fn family() -> (tempfile::TempDir, std::path::PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let id = |n: u8| format!("{n:08x}-{ID}");
        let project = |name: &str, lists: &[&str], ty: &str, to: &str, items: &str| {
            let lists: String = (lists.iter())
                .map(|p| format!("  - {{id: {p}, path: ../{p}}}\n"))
                .collect();
            let model = format!(
                "id: {name}\nexternals:\n{lists}files:\n  - {{name: markdown, tags: hidden}}\nitems:\n  \
                 - {{name: {ty}, fields: [{{name: key, type: string, unique: true}}]}}\nlinks:\n  \
                 - {{name: uses, from: {ty}, to: '{to}'}}\n"
            );
            std::fs::create_dir_all(top.join(name)).unwrap();
            std::fs::write(top.join(name).join("tyr-model.yaml"), model).unwrap();
            std::fs::write(top.join(name).join("i.md"), items).unwrap();
        };
        let item = |n: u8, ty: &str, key: &str, to: Option<(&str, u8)>| {
            let link = to.map_or(String::new(), |(p, t)| {
                format!(
                    "<tyr-link type=\"uses\" project=\"{p}\" target=\"{}\"/>\n",
                    id(t)
                )
            });
            format!(
                "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\n{key}\n{link}</tyr-item>\n\n",
                id(n)
            )
        };
        let reqs = item(1, "req", "R1", None)
            + &item(2, "req", "R2", None)
            + &item(3, "req", "R3", Some(("sup", 0x51)));
        let of_lib = |n: u8, t: u8| item(n, "need", "N1", Some(("lib", t)));
        project("lib", &["app", "other", "sup"], "req", "sup:part", &reqs);
        project("app", &["lib", "part"], "need", "lib:req", &of_lib(0x11, 1));
        project("other", &["lib"], "need", "lib:req", &of_lib(0x12, 2));
        let part = item(0x13, "need", "P1", Some(("lib", 3)));
        project("part", &["lib"], "need", "lib:req", &part);
        project(
            "sup",
            &["lib"],
            "part",
            "lib:req",
            &item(0x51, "part", "S1", None),
        );
        (d, top)
    }

    /// The keys of `lib`'s items that the query `q` finds, asked from the project `from`.
    fn asked(top: &Path, from: &str, q: &str) -> Result<Vec<String>, String> {
        let ws = Workspace::open(&top.join(from), Access::ReadOnly).unwrap();
        let args = crate::api::list::ListArgs {
            query: Some(q.into()),
            project: (from != "lib").then(|| "lib".to_string()),
            ..Default::default()
        };
        let found = crate::api::list::list(&ws, &args).map_err(|e| e.message)?;
        Ok((found.items.iter())
            .map(|i| i.summary.name().to_string())
            .collect())
    }

    /// <tyr-item id="bb4b0204-9166-47bf-8c93-309c2880d0ed" type="unittest">
    /// Asked from a customer of a product, `linked_from`, `reached_by` and `related` count the
    /// links written in it and in the projects it lists, never those of another customer that
    /// only the product lists: the answers are the same when that one is gone. A key means the
    /// item of a listed project, also when the other customer has one like it, and a key that
    /// only the other customer has is refused as unknown. The product, which lists them all,
    /// counts every link, and an item of the product's supplier is found from the customer too,
    /// by the product's own link into it.
    /// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
    /// </tyr-item>
    #[test]
    fn queries_count_the_links_of_listed_projects_alone() {
        let (_d, top) = family();
        // An item only the other customer has.
        let extra = format!(
            "<tyr-item id=\"00000014-{ID}\" type=\"need\" key=\"O9\">\nO9\n\
             <tyr-link type=\"uses\" project=\"lib\" target=\"00000001-{ID}\"/>\n</tyr-item>\n"
        );
        let file = top.join("other/i.md");
        let text = std::fs::read_to_string(&file).unwrap() + &extra;
        std::fs::write(&file, text).unwrap();
        let from_app = || {
            let app = |q: &str| asked(&top, "app", q);
            assert_eq!(app(r#"linked_from("uses")"#).unwrap(), ["R1", "R3"]);
            assert_eq!(app(r#"!linked_from("uses")"#).unwrap(), ["R2"]);
            assert_eq!(app(r#"reached_by("N1")"#).unwrap(), ["R1"]);
            assert_eq!(app(r#"related("N1")"#).unwrap(), ["R1"]);
            assert_eq!(app(r#"reached_by("P1")"#).unwrap(), ["R3"]);
            assert_eq!(app(r#"reaches("S1")"#).unwrap(), ["R3"]);
            assert_eq!(app(r#"reaches("sup:S1")"#).unwrap(), ["R3"]);
            for q in [r#"!reached_by("O9")"#, r#"related("other:O9")"#] {
                let e = app(q).unwrap_err();
                assert!(
                    e.contains("no item matches") && !e.contains("did you"),
                    "{q}: {e}"
                );
            }
        };
        from_app();
        let lib = |q: &str| asked(&top, "lib", q);
        assert_eq!(lib(r#"linked_from("uses")"#).unwrap(), ["R1", "R2"]);
        assert_eq!(lib(r#"reached_by("other:N1")"#).unwrap(), ["R2"]);
        assert_eq!(lib(r#"related("O9")"#).unwrap(), ["R1"]);
        std::fs::remove_dir_all(top.join("other")).unwrap();
        from_app();
    }

    /// <tyr-item id="0e32c4a5-a85c-4473-9163-c28fd87332c7" type="unittest">
    /// An obsolete item of another project counts for `linked_from` as little as one of the
    /// project asked, whether it stands in the opened project or in one that it lists;
    /// `reached_by` and `related` still follow its link.
    /// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn linked_from_leaves_out_obsolete_items_of_other_projects() {
        let (_d, top) = family();
        let retire = |name: &str| {
            let file = top.join(name).join("i.md");
            let text = std::fs::read_to_string(&file).unwrap();
            let text = text.replace("type=\"need\"", "type=\"need\" obsolete=\"true\"");
            std::fs::write(&file, text).unwrap();
        };
        let from = |from: &str, q: &str| asked(&top, from, q).unwrap();
        let (to, not) = ("linked_from(\"uses\")", "!linked_from(\"uses\")");
        assert_eq!(from("app", to), ["R1", "R3"]);
        retire("part");
        assert_eq!(
            (from("app", to), from("app", not)),
            (vec!["R1".into()], vec!["R2".into(), "R3".into()])
        );
        retire("app");
        assert!(from("app", to).is_empty());
        assert_eq!(from("lib", to), ["R2"]);
        assert_eq!(from("lib", not), ["R1", "R3"]);
        assert_eq!(from("app", "reached_by(\"N1\")"), ["R1"]);
        assert_eq!(from("app", "related(\"P1\")"), ["R3"]);
    }

    /// <tyr-item id="b954ca2d-5cbf-4a6b-a3af-a8f8b748b7e7" type="unittest">
    /// The projects a report names are those the model lists and those a definition it takes
    /// comes through, each step of the way: the type `app` takes from `lib`, which has it by
    /// `mid` from `base`, brings in both, though `app` lists neither. A project that `lib`
    /// lists for another reason is not named, nor one that `mid` lists; one listed and not
    /// there is, with why.
    /// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
    /// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_report_names_the_projects_it_rests_on() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let project = |name: &str, lists: &str, items: &str| {
            std::fs::create_dir_all(top.join(name)).unwrap();
            let model = format!("id: {name}\nexternals:\n{lists}items:\n  - name: own\n{items}");
            std::fs::write(top.join(name).join("tyr-model.yaml"), model).unwrap();
        };
        let takes = |p: &str| format!("  - {{id: {p}, path: ../{p}, uses: {{items: [req]}}}}\n");
        let lists = |p: &str| format!("  - {{id: {p}, path: ../{p}}}\n");
        project("app", &(takes("lib") + &lists("gone")), "");
        project("lib", &(takes("mid") + &lists("other") + &lists("app")), "");
        project("mid", &(takes("base") + &lists("more")), "");
        project("base", &lists("lib"), "  - name: req\n");
        project("other", &lists("lib"), "");
        project("more", &lists("lib"), "");
        let ws = Workspace::open(&top.join("app"), Access::ReadOnly).unwrap();
        let s = crate::api::stamp::stamp(&ws).unwrap();
        let mut ids: Vec<&str> = s.externals.iter().map(|e| e.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["base", "gone", "lib", "mid"]);
        let gone = s.externals.iter().find(|e| e.id == "gone").unwrap();
        assert!(gone.model.is_none() && gone.problem.is_some());
        let info = crate::api::info::run(&ws, &Default::default()).unwrap();
        let mut ids: Vec<&str> = info.externals.iter().map(|e| e.id.as_str()).collect();
        ids.sort_unstable();
        assert_eq!(ids, ["base", "gone", "lib", "mid"]);
    }

    /// <tyr-item id="8a9fda34-3c2e-4a7d-8e95-e966924b6100" type="unittest">
    /// Whatever else says who links to an item counts the same projects: a table's column
    /// `linked_from` and `tyr list --select`, what a review shows beside a link, and the look
    /// before a delete, which says that no other item links so though another customer's does. In
    /// a text, that customer's key is no item's name, so an autolink matches it; a listed
    /// project's key is one.
    /// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_links_to_an_item_is_said_of_listed_projects_alone() {
        let (_d, top) = family();
        let more = |file: &str, text: &str| {
            let was = std::fs::read_to_string(top.join(file)).unwrap();
            std::fs::write(top.join(file), was + text).unwrap();
        };
        // Another customer's item uses R1 as `app`'s does.
        let extra = format!(
            "<tyr-item id=\"00000014-{ID}\" type=\"need\" key=\"O9\">\nO9\n\
             <tyr-link type=\"uses\" project=\"lib\" target=\"00000001-{ID}\"/>\n</tyr-item>\n"
        );
        more("other/i.md", &extra);
        let link =
            "autolinks:\n  - {name: any, match: '[A-Z]\\d', url: 'https://example.com/$0'}\n";
        more("app/tyr-model.yaml", link);
        let said = || {
            let ws = Workspace::open(&top.join("app"), Access::ReadOnly).unwrap();
            let w = ws.snapshot().world();
            let r1 = ws.resolve_any("lib:R1").unwrap();
            let args = crate::api::list::ListArgs {
                project: Some("lib".into()),
                select: vec!["key".into(), "linked_from".into()],
                ..Default::default()
            };
            let rows = crate::api::list::list(&ws, &args).unwrap().rows.unwrap();
            let look = crate::api::delete::look(&ws, "N1").unwrap();
            (
                crate::refs::cell(&w, r1, "linked_from"),
                serde_json::to_string(&rows).unwrap(),
                crate::api::review::card::beside(&ws, "N1", "uses", "lib:R1").types,
                (look.says.iter().filter(|s| s.warns))
                    .map(|s| s.text.clone())
                    .collect::<Vec<_>>(),
                crate::refs::display_in(&w, 0, "O9 and P1"),
            )
        };
        let there = said();
        assert_eq!(there.0, "uses app:N1");
        let rows = r#"[["R1",["N1 uses"]],["R2",[]],["R3",["part:P1 uses"]]]"#;
        assert_eq!(there.1, rows);
        assert!(there.2.is_empty(), "{:?}", there.2);
        assert_eq!(there.3, ["No other item uses lib:R1."]);
        assert_eq!(there.4, "[O9](https://example.com/O9) and P1");
        std::fs::remove_dir_all(top.join("other")).unwrap();
        assert_eq!(said(), there);
    }
}
