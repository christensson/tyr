//! What a new item downstream of another most likely is, for the lists of both UIs: its type
//! and link ([`ways`]) and its file ([`files`]), the likeliest first. Only the order is
//! decided here; the user chooses.

use std::cmp::Reverse;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use crate::Result;
use crate::api::Workspace;
use crate::api::wire::Way;
use crate::diagnostic::Severity;
use crate::model::Direction;
use crate::scan::Item;

/// The types an item downstream of item `parent` may have, each with its link: those whose
/// link `parent` lacks first (required, then wanted), then those that most items below items
/// of its type have, then as the model has them. Each once, though the model has several
/// rules of one name.
pub fn ways(ws: &Workspace, parent: usize) -> Vec<Way> {
    let project = ws.project();
    let model = &project.model;
    let of = ws.item(parent).item_type.as_str();
    let mut ways: Vec<Way> = Vec::new();
    for rule in &model.links {
        let (down, reaches, types) = match rule.direction {
            Direction::Up => (false, rule.allows_to(of), &rule.from),
            Direction::Down => (true, rule.allows_from(of), &rule.to),
        };
        for t in model.items.iter().filter(|t| types.contains(&t.name)) {
            let new = |w: &Way| w.item_type == t.name && w.link == rule.name && w.down == down;
            if reaches && !ways.iter().any(new) {
                ways.push(Way {
                    item_type: t.name.clone(),
                    link: rule.name.clone(),
                    down,
                    file: None,
                });
            }
        }
    }
    let below = below(ws, of);
    let snap = ws.snapshot();
    let lacks = crate::check::coverage_where(&snap.world(), &|i| i == parent, false);
    let rank = |w: &Way| {
        let lacked = (lacks.iter())
            .filter(|c| c.incoming != w.down && c.missing.contains(&parent))
            .filter(|c| c.link == w.link || c.any_of.contains(&w.link))
            .filter(|c| c.other_types.is_empty() || c.other_types.contains(&w.item_type))
            .map(|c| if c.severity == Severity::Error { 2 } else { 1 })
            .max();
        let n = below.get(&(w.item_type.as_str(), w.link.as_str(), w.down));
        (
            Reverse(lacked.unwrap_or(0)),
            Reverse(n.copied().unwrap_or(0)),
        )
    };
    ways.sort_by_cached_key(rank);
    ways
}

/// How many items lie directly below items of type `of`, by their type, their link and
/// whether the upper item writes it. Obsolete ones do not count.
fn below<'a>(ws: &'a Workspace, of: &str) -> BTreeMap<(&'a str, &'a str, bool), usize> {
    let (project, graph) = (ws.project(), ws.graph());
    let mut count = BTreeMap::new();
    for (i, it) in project.items.iter().enumerate() {
        if it.obsolete || it.item_type != of {
            continue;
        }
        for e in graph.neighbours(project, i, Direction::Down) {
            let other = &project.items[e.other];
            if !other.obsolete {
                let link = graph.link_type(&project.items, i, &e);
                let way = (other.item_type.as_str(), link, e.outgoing);
                *count.entry(way).or_default() += 1;
            }
        }
    }
    count
}

/// The files that hold items of type `item_type` and may take one more, for a new one
/// downstream of `parent`, the likeliest first: that of `parent`'s last item of the type,
/// else of the item of the type below the item nearest to `parent`; then as [`by_most`].
/// Obsolete items do not count.
pub fn files(ws: &Workspace, item_type: &str, parent: Option<usize>) -> Vec<String> {
    let (project, graph) = (ws.project(), ws.graph());
    let Some(def) = project.model.item_type(item_type) else {
        return Vec::new();
    };
    let mut paths: BTreeMap<&str, &Path> = BTreeMap::new();
    let mut nearest: Option<((usize, Reverse<usize>), &str)> = None;
    let of_type = |it: &Item| !it.obsolete && it.item_type == item_type;
    for (i, it) in project
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| of_type(it))
    {
        paths.entry(&it.file).or_insert(&it.path);
        let Some(parent) = parent else { continue };
        let up = graph.neighbours(project, i, Direction::Up);
        let far = up.iter().map(|e| e.other.abs_diff(parent)).min();
        if let Some(far) = far.map(|f| (f, Reverse(i)))
            && nearest.is_none_or(|(best, _)| far < best)
        {
            nearest = Some((far, &it.file));
        }
    }
    let held = (project.items.iter().filter(|it| of_type(it))).map(|it| it.file.as_str());
    (by_most(held, nearest.map(|(_, f)| f)).into_iter())
        .filter(|f| super::moving::type_allowed_in(&project.model, def, paths[f]).is_ok())
        .map(str::to_string)
        .collect()
}

/// A file a new item may go in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Offered {
    /// Its path in the project.
    pub file: String,
    /// How many items it holds, in words: `no items`, `3 items`.
    pub holds: String,
}

/// Every file a new item of type `item_type` may go in, for the lists of both UIs, each with
/// how many items it holds (the obsolete ones where `obsolete`): the likely ones downstream of
/// `parent` ([`files`]), then the other Markdown documents, also those without items, then the
/// source files with items, and last those without, each by path. It walks the project and
/// reads no file.
pub fn offered(
    ws: &Workspace,
    item_type: &str,
    parent: Option<usize>,
    obsolete: bool,
) -> Vec<Offered> {
    let project = ws.project();
    let model = &project.model;
    // How many it holds, and how many of them count.
    let mut held: HashMap<&str, (usize, usize)> = HashMap::new();
    for it in &project.items {
        let n = held.entry(&it.file).or_default();
        n.0 += 1;
        n.1 += usize::from(obsolete || !it.obsolete);
    }
    let likely = files(ws, item_type, parent);
    let likely: HashMap<&str, usize> = likely.iter().map(String::as_str).zip(0..).collect();
    let mut all: Vec<(usize, bool, bool, String)> = crate::scan::files_for_items(model)
        .into_iter()
        .filter(|(_, types)| types.iter().any(|t| t == item_type))
        .map(|(file, _)| {
            let place = likely.get(file.as_str()).copied().unwrap_or(usize::MAX);
            let markdown = (model.file_type_for(Path::new(&file))).is_some_and(|t| t.is_markdown());
            let empty = !markdown && !held.contains_key(file.as_str());
            (place, !markdown, empty, file)
        })
        .collect();
    all.sort();
    (all.into_iter())
        .map(|(.., file)| Offered {
            holds: match held.get(file.as_str()).map_or(0, |n| n.1) {
                0 => "no items".to_string(),
                1 => "1 item".to_string(),
                n => format!("{n} items"),
            },
            file,
        })
        .collect()
}

/// The files `held`, one for each item of a type: `first`, then the one with the most, those
/// with as many by name. The browser applies it to the index it holds.
pub fn by_most<'a>(held: impl Iterator<Item = &'a str>, first: Option<&str>) -> Vec<&'a str> {
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for f in held {
        *count.entry(f).or_default() += 1;
    }
    let mut files: Vec<(&str, usize)> = count.into_iter().collect();
    files.sort_by_key(|&(f, n)| (Some(f) != first, Reverse(n)));
    files.into_iter().map(|(f, _)| f).collect()
}

/// [`ways`] for the web UI, each with the first of its [`files`]; `item` as arguments name
/// one.
pub fn likely(ws: &Workspace, item: &str) -> Result<Vec<Way>> {
    let parent = ws.resolve(item)?;
    let mut ways = ways(ws, parent);
    for w in &mut ways {
        w.file = files(ws, &w.item_type, Some(parent)).into_iter().next();
    }
    Ok(ways)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;

    const MODEL: &str = "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - {name: record, fields: &f [{name: key, type: string, unique: true}, {name: by, type: string}]}\n  - {name: decision, fields: *f}\n  - {name: sys, fields: *f}\n  - {name: sw, fields: *f}\n  - {name: test, fields: *f, paths: ['tests/**']}\nlinks:\n  - {name: reviews, from: record, to: sys}\n  - {name: decides, from: decision, to: sys, require_incoming: warn}\n  - {name: refines, from: sw, to: sys}\n  - {name: verifies, from: test, to: sys}\n  - {name: verifies, from: test, to: sys, require_incoming: {except: [{items: 'by == \"review\"', reason: R}]}}\n  - {name: splits, from: sys, to: sw, direction: down}\n";

    /// An item `key` of type `ty` with links `NAME KEY`, its id made of the key.
    fn item(ty: &str, key: &str, rest: &str, links: &[&str]) -> String {
        let id = |k: &str| {
            format!(
                "{:0>8}-0000-4000-8000-000000000001",
                k.replace(['S', 'W', 'T', 'R', 'D'], "a")
            )
        };
        let links: String = (links.iter())
            .filter_map(|l| l.split_once(' '))
            .map(|(n, to)| format!("<tyr-link type=\"{n}\" target=\"{}\"/>\n", id(to)))
            .collect();
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\"{rest}>\nThe {key}\n<tyr-field name=\"key\">{key}</tyr-field>\n{links}</tyr-item>\n\n",
            id(key)
        )
    }

    fn open(files: &[(&str, String)]) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        for (f, text) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        (d, ws)
    }

    fn types(ws: &Workspace, key: &str) -> Vec<String> {
        (ways(ws, ws.resolve(key).unwrap()).into_iter())
            .map(|w| {
                format!(
                    "{} {}{}",
                    w.item_type,
                    w.link,
                    if w.down { " down" } else { "" }
                )
            })
            .collect()
    }

    /// <tyr-item id="0873dcb3-1972-40a5-8c2e-d60de642fb06" type="unittest">
    /// The types of a new item downstream are offered once each: first one whose required
    /// link the item lacks, then one whose link the model only wants, then the one that most
    /// items below such items have, then as the model has them; an item that has the link, or
    /// is excused from it, does not get that type first, and obsolete items do not count.
    /// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_type_missing_comes_first() {
        let sys = [
            item("sys", "1", "", &[]),
            item("sys", "2", "", &[]),
            item("sys", "3", " by=\"review\"", &[]),
        ]
        .concat();
        let sw = [
            item("sw", "W1", "", &["refines 2"]),
            item("sw", "W2", "", &["refines 2"]),
            item("record", "R1", "", &["reviews 2"]),
            item("record", "R2", " obsolete=\"true\"", &["reviews 2"]),
            item("record", "R3", " obsolete=\"true\"", &["reviews 2"]),
            item("decision", "D1", "", &["decides 2"]),
        ]
        .concat();
        let test = item("test", "T1", "", &["verifies 2"]);
        let (_d, ws) = open(&[("a.md", sys), ("b.md", sw), ("tests/t.md", test)]);
        let model = ["record reviews", "test verifies", "sw splits down"];
        assert_eq!(
            types(&ws, "1"),
            [
                "test verifies",
                "decision decides",
                "sw refines",
                "record reviews",
                "sw splits down"
            ]
        );
        // It lacks nothing.
        assert_eq!(
            types(&ws, "2"),
            [
                "sw refines",
                "record reviews",
                "decision decides",
                "test verifies",
                model[2]
            ]
        );
        // Excused from the test.
        assert_eq!(
            types(&ws, "3"),
            [
                "decision decides",
                "sw refines",
                "record reviews",
                "test verifies",
                model[2]
            ]
        );
    }

    /// <tyr-item id="582880df-ced2-441a-9f82-a9e9e888a33e" type="unittest">
    /// The file of a new item downstream is that of the last item of its type below the same
    /// item, else that of the one below the nearest item, then the file with the most items
    /// of the type; without a file that holds the type, or where the type may not be, none.
    /// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_file_that_holds_the_type_comes_first() {
        let sys: String = (1..=4)
            .map(|k| item("sys", &k.to_string(), "", &[]))
            .collect();
        let (_d, ws) = open(&[
            ("a.md", sys),
            ("arch.md", item("sw", "W1", "", &["refines 4"])),
            (
                "big.md",
                (5..8)
                    .map(|k| item("sw", &format!("W{k}"), "", &[]))
                    .collect(),
            ),
            (
                "export.md",
                item("sw", "W2", "", &["refines 1"]) + &item("sw", "W3", " obsolete=\"true\"", &[]),
            ),
            ("t.md", item("test", "T1", "", &["verifies 1"])),
        ]);
        let of = |ty: &str, key: Option<&str>| files(&ws, ty, key.map(|k| ws.resolve(k).unwrap()));
        assert_eq!(of("sw", Some("1")), ["export.md", "big.md", "arch.md"]);
        // 2 has none: beside 1's, whose neighbour it is.
        assert_eq!(of("sw", Some("2")), ["export.md", "big.md", "arch.md"]);
        assert_eq!(of("sw", Some("4")), ["arch.md", "big.md", "export.md"]);
        assert_eq!(of("sw", None), ["big.md", "arch.md", "export.md"]);
        assert!(of("record", Some("1")).is_empty());
        // The model allows tests in `tests/` alone.
        assert!(of("test", Some("1")).is_empty());
        let likely = likely(&ws, "2").unwrap();
        let sw = likely.iter().find(|w| w.link == "refines").unwrap();
        assert_eq!(sw.file.as_deref(), Some("export.md"));
        assert!(
            likely
                .iter()
                .all(|w| w.link != "reviews" || w.file.is_none())
        );
    }

    /// <tyr-item id="c2c0e5d5-7f55-4127-8001-85ec5b1e8323" type="unittest">
    /// The files offered to a new item are the likely ones, then the other documents, also those
    /// without items, the source files with items and last those without, each by path with how many
    /// it holds; none the type may not be in, that is ignored, or that no file type reads. 16
    /// times the files cost less than 64 times the allocations.
    /// <tyr-link type="verifies" target="ba5dc96f-d327-42e0-9e71-14def65a4f72"></tyr-link>
    /// </tyr-item>
    #[test]
    fn every_file_a_new_item_may_go_in() {
        let rs = |id: &str, ty: &str| {
            format!(
                "// <tyr-item id=\"{id}-0000-4000-8000-000000000001\" type=\"{ty}\">T</tyr-item>\n"
            )
        };
        let model = "items:\n  - {name: sys}\n  - {name: test, paths: ['tests/**']}\nlinks:\n  - {name: verifies, from: test, to: sys}\n";
        let d = tempfile::tempdir().unwrap();
        let write = |f: &str, text: &str| {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        };
        write("tyr-model.yaml", model);
        write("s.md", &rs("aaaaaaa1", "sys").replace("// ", ""));
        write(
            "tests/z.rs",
            &(rs("bbbbbbb1", "test") + &rs("bbbbbbb2", "test")),
        );
        write(
            "tests/k.rs",
            &rs("ccccccc1", "test").replace(" type", " obsolete=\"true\" type"),
        );
        write("tests/a.c", "void test_a(void) {}\n");
        write("tests/n.md", "# N\n");
        write("tests/x.bin", "x");
        write("src/a.rs", "fn a() {}\n");
        write("tests/gen/b.c", "x\n");
        write(".tyrignore", "gen/\n");
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let of = |ty: &str, obsolete: bool| -> Vec<String> {
            let all = offered(&ws, ty, None, obsolete).into_iter();
            all.map(|f| format!("{} {}", f.file, f.holds)).collect()
        };
        assert_eq!(
            of("test", false),
            [
                "tests/z.rs 2 items",
                "tests/n.md no items",
                "tests/k.rs no items",
                "tests/a.c no items"
            ]
        );
        assert_eq!(of("test", true)[2], "tests/k.rs 1 item");
        assert_eq!(of("sys", false)[0], "s.md 1 item");
        assert!(of("sys", false).contains(&"src/a.rs no items".to_string()));

        let open = |n: usize| {
            let (d, _) = open(&[]);
            std::fs::create_dir(d.path().join("tests")).unwrap();
            for k in 0..n {
                std::fs::write(d.path().join(format!("tests/{k}.c")), "").unwrap();
            }
            let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
            (d, ws)
        };
        let ((_a, few), (_b, many)) = (open(20), open(320));
        let look = |ws: &Workspace, n: usize| {
            crate::growth::step_by(n);
            assert_eq!(offered(ws, "test", None, false).len(), n);
        };
        let g = crate::growth::growth(20, || look(&few, 20), || look(&many, 320));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
