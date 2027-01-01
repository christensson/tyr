//! Finding an item to choose, in the project and in those its model lists: what the web
//! UI's pickers ask the server, since the browser holds the items of one project only.
//! The terminal UI's pickers have the workspace itself, and rank with the same
//! [`fuzzy`](crate::fuzzy).

use std::collections::HashMap;

use super::Workspace;
pub use super::wire::{FindArgs, FindResult};
use crate::graph::{ItemRef, key_in};
use crate::users::Listed;

/// How many items are given when [`FindArgs::limit`] says nothing.
const LIMIT: usize = 50;

/// The items `args` asks for, best first. The item its words name (a key, an id, or
/// `PROJECT:KEY`) comes first, then by how well the words match, those with a key first
/// among equals, then the project's own; no scattered letters while an item holds the words
/// as typed. Obsolete items and those of a project the model does not list itself are
/// never given. Words that name one that can't be chosen give nothing and say why: the next
/// best one would be taken for it. Of a project not listed nothing is said.
pub fn find(ws: &Workspace, args: &FindArgs) -> FindResult {
    let snap = ws.snapshot();
    let w = snap.world();
    let listed = Listed::new(&w);
    let model = &ws.project().model;
    // Whether the link may go to a type: asked once per type.
    let mut allowed: HashMap<(usize, &str), bool> = HashMap::new();
    let is = |x: &String, k: usize, id: &str| match x.rsplit_once(':') {
        Some((p, x)) => x == id && w.ids[k] == Some(p),
        None => k == 0 && x == id,
    };
    let words = args.words.trim();
    let named = (!words.is_empty())
        .then(|| ws.resolve_any(words).ok())
        .flatten();
    // The project and the name the words give, in lower case. A short word may be the start
    // of an id by chance, so an id is named by as much of it as a short id has.
    let (only, name) = match words.rsplit_once(':') {
        Some((p, name)) => match ws.project_index(p) {
            Ok(Some(k)) => (Some(k), name),
            _ => (None, words),
        },
        None => (None, words),
    };
    let name = name.trim().to_lowercase();
    let calls = |k: usize, r: ItemRef, key: Option<&str>| {
        let it = ws.item_ref(r);
        let by_id = it.id.starts_with(&name);
        let keyed = || key.is_some_and(|key| crate::fuzzy::is_one_of(&name, &[key]));
        !name.is_empty()
            && only.is_none_or(|o| o == k)
            && (keyed() || by_id && name.len() >= 8 || !by_id && named == Some(r))
    };
    // Of the items the words call by name, the one meant: the one they name as written, else
    // one of this project, else one that can be chosen; and why it can't be.
    let mut meant: Option<((bool, bool, bool), Option<String>)> = None;
    // The rank: the item named, then the score, then those with a key, then the order; and
    // whether it holds the words as typed.
    let mut found: Vec<((bool, i64, bool), bool, ItemRef)> = Vec::new();
    for k in (0..w.members.len()).filter(|&k| listed.sees(k)) {
        let Some(m) = w.member(k) else { continue };
        for (item, it) in m.project.items.iter().enumerate() {
            crate::stop::here();
            let r = ItemRef { project: k, item };
            let key = key_in(&m.project.model, it);
            let allowed = args.from.is_empty()
                || *allowed.entry((k, &it.item_type)).or_insert_with(|| {
                    let to = w.type_name(r, 0);
                    (args.from.iter()).all(|from| {
                        let links = model.links_between(from, &to);
                        (args.link.as_deref()).map_or(!links.is_empty(), |l| links.contains(&l))
                    })
                });
            let itself = args.without.iter().any(|x| is(x, k, &it.id));
            let now = args.now.as_ref().is_some_and(|x| is(x, k, &it.id));
            let chosen = !it.obsolete && !itself && !now && allowed;
            if calls(k, r, key.as_deref()) {
                let rank = (named == Some(r), k == 0, chosen);
                if meant.as_ref().is_none_or(|(best, _)| rank > *best) {
                    let called = match w.ids[k].filter(|_| k > 0) {
                        Some(p) => format!("{p}:{}", key.as_deref().unwrap_or(it.short_id())),
                        None => key.as_deref().unwrap_or(it.short_id()).to_string(),
                    };
                    let why = (!chosen).then(|| match () {
                        _ if itself => is_itself(&called),
                        _ if now => is_target_now(&called),
                        _ if !allowed => no_link(&called, &it.item_type, &args.from.join(", ")),
                        _ => is_obsolete(&called),
                    });
                    meant = Some((rank, why));
                }
            }
            if !chosen {
                continue;
            }
            let keyed = key.is_some();
            let matched = if words.is_empty() {
                Some((0, true))
            } else {
                let key = key.unwrap_or_default();
                let mut text = format!(
                    "{key} {} {} {} {}",
                    it.title,
                    it.item_type,
                    it.short_id(),
                    it.data
                );
                if let Some(id) = w.ids[k].filter(|_| k > 0) {
                    text.push_str(&format!("  {id}:{key}"));
                }
                // By the text without its key too: a long key moves the title to the right,
                // which must not put it behind the same title without a key.
                let keyless = keyed.then(|| &text[key.len()..]);
                crate::fuzzy::matched(words, &text).map(|(score, typed)| {
                    let other = keyless.and_then(|t| crate::fuzzy::matched(words, t));
                    (other.map_or(score, |(s, _)| s.max(score)), typed)
                })
            };
            let first = named == Some(r);
            if let Some((score, typed)) = matched.or_else(|| first.then_some((0, true))) {
                found.push(((first, score, keyed), typed || first, r));
            }
        }
    }
    let why = meant.and_then(|(_, why)| why);
    if why.is_some() {
        found.clear();
    }
    crate::fuzzy::leave_scattered(&mut found, |(_, typed, _)| *typed);
    // Stable: equal ones stay in the order of the projects and files.
    found.sort_by_key(|(rank, ..)| std::cmp::Reverse(*rank));
    let limit = args.limit.unwrap_or(LIMIT);
    FindResult {
        more: found.len().saturating_sub(limit),
        items: (found.iter().take(limit))
            .map(|(.., r)| ws.summary_ref(*r))
            .collect(),
        hashes: (found.iter().take(limit))
            .map(|(.., r)| ws.item_ref(*r).hash())
            .collect(),
        unavailable: (listed.unavailable.iter()).map(|p| p.to_string()).collect(),
        why,
    }
}

/// Why the obsolete item `name` is not offered.
pub fn is_obsolete(name: &str) -> String {
    format!("{name} is obsolete")
}

/// Why the item `name`, which the link is written on, is not offered.
pub fn is_itself(name: &str) -> String {
    format!("{name} is the item itself")
}

/// Why the item `name` is not offered where its link is to lead elsewhere.
pub fn is_target_now(name: &str) -> String {
    format!("{name} is where it leads now")
}

/// Why the item `name` of type `ty` is not offered to a link from an item of type `from`.
pub fn no_link(name: &str, ty: &str, from: &str) -> String {
    format!("{name} is a {ty}: no such link from a {from} may go there")
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;
    use crate::api::Access;

    const ID: &str = "0000-4000-8000-000000000001";

    /// A product that lists the customers a and b, which list it, and a customer c that is
    /// not there; each customer has a requirement of its own.
    fn projects(top: &Path) {
        let write = |p: &str, text: &str| {
            let p = top.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        let item = |id: &str, ty: &str, key: &str, rest: &str| {
            format!(
                "<tyr-item id=\"{id}-{ID}\" type=\"{ty}\">\n{rest}\n<tyr-field name=\"key\">{key}</tyr-field>\n</tyr-item>\n\n"
            )
        };
        let field = "fields: [{name: key, type: string, unique: true}]";
        let files = "files:\n  - {name: markdown, tags: hidden}\n";
        write(
            "pump/tyr-model.yaml",
            &format!(
                "id: demo/pump\nexternals:\n  - {{id: demo/a, path: ../a}}\n  - {{id: demo/b, path: ../b}}\n  - {{id: demo/c, path: ../c}}\n{files}items:\n  - {{name: prd, {field}}}\n  - {{name: test, {field}}}\nlinks:\n  - {{name: verifies, from: test, to: prd, direction: up}}\n"
            ),
        );
        let mut text = item("10000001", "prd", "PRD-1", "Deliver the flow");
        text.push_str(&item("10000002", "prd", "PRD-12", "Stop when dry"));
        text.push_str(&item("10000003", "test", "T-1", "Flow of PRD-1 again"));
        text.push_str(&item("10000004", "prd", "PRD-3", "Old flow").replacen(
            "type=",
            "obsolete=\"true\" type=",
            1,
        ));
        write("pump/p.md", &text);
        for (c, id) in [("a", "aaaaaaaa"), ("b", "bbbbbbbb")] {
            write(
                &format!("{c}/tyr-model.yaml"),
                &format!(
                    "id: demo/{c}\nexternals:\n  - {{id: demo/pump, path: ../pump}}\n{files}items:\n  - {{name: sw, {field}}}\nlinks:\n  - {{name: satisfies, from: sw, to: 'demo/pump:prd', direction: up}}\n  - {{name: refines, from: sw, to: sw, direction: up}}\n"
                ),
            );
            let key = format!("{}-1", c.to_uppercase());
            let rest = format!(
                "Flow for {c}\n<tyr-link type=\"satisfies\" project=\"demo/pump\" target=\"10000001-{ID}\"/>"
            );
            write(&format!("{c}/r.md"), &item(id, "sw", &key, &rest));
        }
    }

    fn names(r: &FindResult) -> Vec<String> {
        (r.items.iter())
            .map(|i| match &i.project {
                Some(p) => format!("{p}:{}", i.key.as_deref().unwrap_or("-")),
                None => i.key.clone().unwrap_or_default(),
            })
            .collect()
    }

    fn asked(words: &str) -> FindArgs {
        FindArgs {
            words: words.into(),
            ..FindArgs::default()
        }
    }

    /// <tyr-item id="d10f074e-a1db-4d57-842c-7cc3a365dc7a" type="unittest">
    /// Items are found in the project and in those its model lists: one named by its key, id
    /// or `PROJECT:KEY` first, the project's own first among equals, obsolete ones never,
    /// and no more than asked for, with how many more there are. For a link only the items
    /// its rules allow from each of the types asked of are given, and
    /// not the item itself nor the one it leads to now. A listed project that is not
    /// available is named. A customer finds nothing of another customer, whom only the
    /// product lists, not even by its key.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// </tyr-item>
    #[test]
    fn items_of_listed_projects_are_found() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        projects(&top);
        let open = |p: &str| Workspace::open(&top.join(p), Access::ReadOnly).unwrap();
        let pump = open("pump");
        let all = find(&pump, &asked(""));
        assert_eq!(
            names(&all),
            ["PRD-1", "PRD-12", "T-1", "demo/a:A-1", "demo/b:B-1"]
        );
        assert_eq!(all.unavailable, ["demo/c"]);
        assert_eq!(
            names(&find(&pump, &asked("prd-1"))),
            ["PRD-1", "T-1", "PRD-12"]
        );
        assert_eq!(names(&find(&pump, &asked("demo/b:B-1"))), ["demo/b:B-1"]);
        assert_eq!(names(&find(&pump, &asked("bbbbbbbb"))), ["demo/b:B-1"]);
        // The own first among equals; the old flow never.
        assert_eq!(
            names(&find(&pump, &asked("flow"))),
            ["PRD-1", "T-1", "demo/a:A-1", "demo/b:B-1"]
        );
        let one = find(
            &pump,
            &FindArgs {
                limit: Some(1),
                ..asked("flow")
            },
        );
        assert_eq!((names(&one), one.more), (vec!["PRD-1".to_string()], 3));

        // From a customer: the targets of its link are the product's.
        let a = open("a");
        let link = |link: &str| FindArgs {
            from: vec!["sw".into()],
            link: Some(link.into()),
            without: vec![format!("aaaaaaaa-{ID}")],
            ..FindArgs::default()
        };
        assert_eq!(
            names(&find(&a, &link("satisfies"))),
            ["demo/pump:PRD-1", "demo/pump:PRD-12"]
        );
        assert!(find(&a, &link("refines")).items.is_empty());
        // Nor the item it leads to now, and only what every type may link to.
        let mut more = link("satisfies");
        more.now = Some(format!("demo/pump:10000001-{ID}"));
        assert_eq!(names(&find(&a, &more)), ["demo/pump:PRD-12"]);
        let mut both = FindArgs {
            from: vec!["test".into()],
            link: Some("verifies".into()),
            ..FindArgs::default()
        };
        assert_eq!(names(&find(&pump, &both)), ["PRD-1", "PRD-12"]);
        both.from.push("prd".into());
        assert!(find(&pump, &both).items.is_empty());
        // Nothing of the other customer, which the product's loading brought along.
        assert!(a.snapshot().world().index_of("demo/b").is_some());
        for words in ["", "flow", "B-1", "demo/b:B-1", "bbbbbbbb", "demo/b"] {
            let r = find(&a, &asked(words));
            assert!(
                r.items
                    .iter()
                    .all(|i| i.project.as_deref() != Some("demo/b")),
                "{words}"
            );
            assert!(r.unavailable.is_empty(), "{:?}", r.unavailable);
        }
    }

    /// <tyr-item id="130ab001-4c2e-47c9-974a-2f34ad3c4b79" type="unittest">
    /// Words that name an item which can't be chosen give nothing, not the next best one, and
    /// say why: an obsolete one, one of a type the link may not go to, the item itself and the
    /// one the link leads to now, named by key in upper or lower case, by id or with its
    /// project. Words that are more or less than its name find the others, as does the start
    /// of its id, and nothing is said of an item of a project that is not listed.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_that_cannot_be_chosen_says_why() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        projects(&top);
        let more = |p: &str, id: &str, ty: &str, key: &str, rest: &str| {
            let p = top.join(p);
            let text = std::fs::read_to_string(&p).unwrap();
            let field = format!("<tyr-field name=\"key\">{key}</tyr-field>");
            let item = format!(
                "\n<tyr-item id=\"{id}-{ID}\" {rest}type=\"{ty}\">\nA need\n{field}\n</tyr-item>\n"
            );
            std::fs::write(&p, text + &item).unwrap();
        };
        more("pump/p.md", "10000005", "prd", "PRD-30", "");
        more("b/r.md", "bbbbbb02", "sw", "B-2", "obsolete=\"true\" ");
        more("b/r.md", "bbbbbb03", "sw", "B-20", "");
        // The own item of a name is meant before one of another project.
        more("a/r.md", "aaaaaa02", "sw", "PRD-1", "obsolete=\"true\" ");
        let open = |p: &str| Workspace::open(&top.join(p), Access::ReadOnly).unwrap();
        let pump = open("pump");
        let says = |ws: &Workspace, args: &FindArgs| {
            let r = find(ws, args);
            assert!(r.why.is_none() || (r.items.is_empty() && r.more == 0));
            (names(&r), r.why.unwrap_or_default())
        };
        let none = |why: &str| (Vec::<String>::new(), why.to_string());
        for words in ["PRD-3", "prd-3", " PRD-3 ", "10000004", "demo/pump:prd-3"] {
            let found = says(&pump, &asked(words));
            assert_eq!(found, none("PRD-3 is obsolete"), "{words}");
        }
        for words in ["B-2", "b-2", "demo/b:B-2", "b:b-2"] {
            let found = says(&pump, &asked(words));
            assert_eq!(found, none("demo/b:B-2 is obsolete"), "{words}");
        }
        // Not its name whole, or by chance the start of its id.
        assert_eq!(says(&pump, &asked("PRD-")).0.len(), 4);
        assert_eq!(says(&pump, &asked("PRD-30")).0, ["PRD-30"]);
        assert_eq!(says(&pump, &asked("bbbbbb02-")).1, "demo/b:B-2 is obsolete");
        assert_eq!(says(&pump, &asked("bbbbbb02")).1, "demo/b:B-2 is obsolete");
        assert_eq!(says(&pump, &asked("bbbbbb0")).1, "");

        let verifies = |words: &str| FindArgs {
            from: vec!["test".into()],
            link: Some("verifies".into()),
            without: vec![format!("10000003-{ID}")],
            now: Some(format!("10000001-{ID}")),
            ..asked(words)
        };
        assert_eq!(
            says(&pump, &verifies("t-1")),
            none("T-1 is the item itself")
        );
        let now = none("PRD-1 is where it leads now");
        assert_eq!(says(&pump, &verifies("PRD-1")), now);
        let mut other = verifies("T-1");
        other.without.clear();
        let why = "T-1 is a test: no such link from a test may go there";
        assert_eq!(says(&pump, &other), none(why));
        assert_eq!(says(&pump, &verifies("prd-12")).0, ["PRD-12"]);

        let a = open("a");
        assert_eq!(says(&a, &asked("prd-1")), none("PRD-1 is obsolete"));
        assert_eq!(says(&a, &asked("demo/pump:prd-1")).0[0], "demo/pump:PRD-1");
        // Another customer's is as one that is not there.
        for (there, not) in [("B-2", "B-9"), ("demo/b:B-2", "demo/b:B-9")] {
            assert_eq!(find(&a, &asked(there)), find(&a, &asked(not)));
        }
    }

    /// <tyr-item id="4c3051f4-fc4a-4c67-8d58-1cddd2e137d6" type="unittest">
    /// Of items that hold the words alike, one with a key comes before a comment in a source
    /// file without one, wherever they stand; an item that has only the letters, scattered, is
    /// left out while one holds the words.
    /// <tyr-link type="verifies" target="2d463d5b-b358-4fad-a13b-e273b1a51261"></tyr-link>
    /// </tyr-item>
    #[test]
    fn an_item_with_a_key_comes_first() {
        const LATE: &str = "The controller shall say to its user the sensor is gone";
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        std::fs::write(
            top.join("tyr-model.yaml"),
            "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: req, fields: [{name: key, type: string, unique: true}]}\n",
        )
        .unwrap();
        let item = |n: u8, title: &str, key: &str| {
            format!("<tyr-item id=\"1000000{n}-{ID}\" type=\"req\">\n{title}\n{key}</tyr-item>\n\n")
        };
        let key = "<tyr-field name=\"key\">R-1</tyr-field>\n";
        let text = item(1, "The probe is missing", "")
            + &item(2, "The probe is missing", key)
            + &item(4, LATE, "")
            + &item(
                5,
                LATE,
                "<tyr-field name=\"key\">SW-CONTROL-118</tyr-field>\n",
            )
            + &item(3, "Promise the boxes, items, moist or not", "");
        std::fs::write(top.join("a.md"), text).unwrap();
        let ws = Workspace::open(&top, Access::ReadOnly).unwrap();
        let found = |words: &str| -> Vec<String> {
            let r = find(&ws, &asked(words));
            r.items.iter().map(|i| i.short_id.clone()).collect()
        };
        assert_eq!(found("probe is mis"), ["10000002", "10000001"]);
        assert_eq!(found("sensor"), ["10000005", "10000004"]);
        assert!(found("prbe").len() == 3, "{:?}", found("prbe"));
    }
}
