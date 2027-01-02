//! Which finding of one version is the same as one of another, for `tyr report --base`: by its
//! code, its item (by id) or file, and its message without places, where an item is named by its
//! id, since its key may have changed, or be another item's now.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use crate::api::Workspace;
use crate::diagnostic::{Code, Diagnostic};
use crate::graph::{Graph, unique_name};
use crate::scan::{Item, Link};

/// A finding's identity across two versions: its code, its item or file, and its message.
pub(super) type Key = (String, String, String);

/// A version whose findings are compared, with what its names mean.
pub(super) struct Version<'a> {
    ws: &'a Workspace,
    /// The id behind each name that means another item, or none, in the other version, while its
    /// item is called otherwise there.
    means: HashMap<String, String>,
    /// How long these names are, the longest first.
    lengths: BTreeSet<std::cmp::Reverse<usize>>,
    /// The ids that several items of one project have in either version, as `PROJECT:ID`: an item
    /// with one is told by its name too.
    shared: Rc<HashSet<String>>,
    /// The links of this project by file, line and column, made when a finding asks.
    links: OnceCell<HashMap<(&'a str, usize, usize), &'a Link>>,
}

/// The ids that several items of one project have, as `PROJECT:ID` (`:ID` of this project).
fn shared_ids(ws: &Workspace) -> Vec<String> {
    let world = ws.snapshot().world();
    (world.members.iter().zip(&world.ids))
        .filter_map(|(m, pid)| Some((m.as_ref()?, pid.unwrap_or_default())))
        .flat_map(|(m, pid)| {
            let id = move |&i: &usize| format!("{pid}:{}", m.project.items[i].id);
            m.graph.copies.iter().map(id)
        })
        .collect()
}

/// The name that messages give each item of this project, by id; none for items that share an
/// id, of which it does not tell which is which.
fn names(ws: &Workspace) -> HashMap<&str, String> {
    let (project, graph) = (ws.project(), ws.graph());
    (project.items.iter().enumerate())
        .filter(|(i, it)| !it.id.is_empty() && !graph.shares_id(*i))
        .map(|(_, it)| (it.id.as_str(), unique_name(project, graph, it)))
        .collect()
}

/// The two versions `a` and `b`, to compare their findings.
pub(super) fn versions<'a>(a: &'a Workspace, b: &'a Workspace) -> [Version<'a>; 2] {
    let (in_a, in_b) = (names(a), names(b));
    fn by_name<'n>(names: &'n HashMap<&str, String>) -> HashMap<&'n str, &'n str> {
        (names.iter()).map(|(id, n)| (n.as_str(), *id)).collect()
    }
    let shared = Rc::new(shared_ids(a).into_iter().chain(shared_ids(b)).collect());
    let version = |ws, here: &HashMap<&str, String>, there: &HashMap<&str, String>| {
        let other = by_name(there);
        let means: HashMap<String, String> = (here.iter())
            .filter(|(id, name)| {
                there.get(*id).is_some_and(|n| n != *name)
                    || other.get(name.as_str()).is_some_and(|of| of != *id)
            })
            .map(|(id, name)| (name.clone(), id.to_string()))
            .collect();
        let lengths = (means.keys()).map(|n| std::cmp::Reverse(n.len())).collect();
        Version {
            ws,
            means,
            lengths,
            shared: Rc::clone(&shared),
            links: OnceCell::new(),
        }
    };
    [version(a, &in_a, &in_b), version(b, &in_b, &in_a)]
}

impl<'a> Version<'a> {
    /// The [`Key`] of a finding of this version.
    pub(super) fn key(&self, d: &Diagnostic) -> Key {
        (
            d.code.as_str().to_string(),
            self.subject(d),
            self.message(d),
        )
    }

    /// The finding's item by its id, else its name as given (an item without an id, or one
    /// that shares it, and then with the id), else its file.
    fn subject(&self, d: &Diagnostic) -> String {
        match &d.item {
            Some(name) => self.item(name),
            None => format!("file {}", d.file),
        }
    }

    /// The item that `name` or `PROJECT:NAME` is in this version: `PROJECT:ID`, with its name
    /// where several have the id; `name` where it finds none.
    fn item(&self, name: &str) -> String {
        let found = |pid: &str, items: &[Item], graph: &Graph, n: &str| {
            let id = &items[graph.first_with_id(items, n)?].id;
            let of = format!("{pid}:{id}");
            Some(match id.is_empty() || self.shared.contains(&of) {
                true => format!("{of} {name}"),
                false => of,
            })
        };
        let own = || found("", &self.ws.project().items, self.ws.graph(), name);
        // `PROJECT:NAME`, an item of another project.
        let external = || {
            let (pid, n) = name.split_once(':')?;
            let world = self.ws.snapshot().world();
            let m = world.member(world.index_of(pid)?)?;
            found(pid, &m.project.items, m.graph, n)
        };
        (own().or_else(external)).unwrap_or_else(|| name.to_string())
    }

    /// The message without its places and what may be said otherwise of the same fault in another
    /// version. An id is put in after the places are out: `p/lib:12345678-…` reads as one.
    fn message(&self, d: &Diagnostic) -> String {
        match d.code {
            // The link is missing in both, whatever is said of links that do not count, of
            // projects not available and of what to do; that of another project's item starts
            // with its key.
            Code::MissingIncomingLink | Code::MissingOutgoingLink => {
                let m = d.message.as_str();
                let m = match m.starts_with("needs ") {
                    true => m,
                    false => m.find("' needs ").map_or(m, |at| &m[at + 2..]),
                };
                let ends = ["; ", " (`tyr link "].iter().filter_map(|e| m.find(e));
                without_places(&m[..ends.min().unwrap_or(m.len())])
            }
            // As the text writes the link.
            Code::BrokenLink => without_places(crate::check::without_the_advice(&d.message)),
            // What the link leads to, here or in another project, as it is written: by its id.
            Code::SuspectLink
            | Code::UnreviewedLink
            | Code::OldFingerprint
            | Code::LinkToObsolete
            | Code::LinkOutsideSelection
            | Code::LinkInsideSelection => self.link(d).unwrap_or_else(|| self.words(d, true)),
            Code::RefToObsolete => {
                let name = (d.message.strip_prefix("reference to "))
                    .and_then(|m| m.strip_suffix(", which is obsolete"));
                name.map_or_else(|| d.message.clone(), |n| self.item(n))
            }
            _ => self.words(d, d.code == Code::LinkCycle),
        }
    }

    /// The words of the message, with ids for names as [`Self::by_id`] puts them in.
    fn words(&self, d: &Diagnostic, prose: bool) -> String {
        let m = without_places(crate::check::without_the_copy(&d.message));
        self.by_id(&m, prose)
    }

    /// The link that `d` stands at: its type, and the project and id of its target.
    fn link(&self, d: &Diagnostic) -> Option<String> {
        let links = self.links.get_or_init(|| {
            let items = self.ws.project().items.iter();
            let of = |it: &'a Item| it.links.iter().map(|l| ((&*it.file, l.line, l.col), l));
            items.flat_map(of).collect()
        });
        let l = links.get(&(d.file.as_str(), d.line, d.col))?;
        let pid = l.project.as_deref().unwrap_or_default();
        Some(format!("{} {pid}:{}", l.link_type, l.target))
    }

    /// `message` with the id of each item in place of its name, where that differs between the
    /// versions: in the commands, and with `prose` in the words around them.
    fn by_id(&self, message: &str, prose: bool) -> String {
        if self.means.is_empty() {
            return message.to_string();
        }
        let mut out = String::with_capacity(message.len());
        let mut command = false;
        let mut last = None;
        let mut rest = message;
        while let Some(c) = rest.chars().next() {
            if c == '`' {
                command = !command;
            }
            let named = ((command || prose) && !last.is_some_and(part_of_a_name))
                .then(|| self.name_at(rest))
                .flatten();
            let n = match named {
                Some((n, id)) => {
                    // A command quotes a name that the shell would take apart.
                    let quote =
                        last.filter(|q| matches!(q, '\'' | '"') && rest[n..].starts_with(*q));
                    if quote.is_some() {
                        out.pop();
                    }
                    out.push_str(id);
                    n + quote.map_or(0, char::len_utf8)
                }
                None => {
                    out.push(c);
                    c.len_utf8()
                }
            };
            last = rest[..n].chars().next_back();
            rest = &rest[n..];
        }
        out
    }

    /// The longest name that `text` starts with and that ends there: its length, and its id.
    fn name_at(&self, text: &str) -> Option<(usize, &str)> {
        (self.lengths.iter()).find_map(|&std::cmp::Reverse(n)| {
            let id = self.means.get(text.get(..n)?)?;
            let mut after = text[n..].chars();
            // A `.` or `:` may end a sentence or stand inside a longer name.
            let ends = match after.next() {
                Some('.' | ':') => !after.next().is_some_and(part_of_a_name),
                Some(c) => !part_of_a_name(c),
                None => true,
            };
            ends.then_some((n, id.as_str()))
        })
    }
}

/// Whether a name next to `c` is part of a longer one (`R-1` in `R-12`, `SUB-R-1`, `lib:R-1`).
fn part_of_a_name(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/' | '#')
}

/// `message` with its places taken out: `FILE:LINE[:COL]`, `line N` and a link's line
/// anchor (`#L4`, `#L4-L9`).
pub fn without_places(message: &str) -> String {
    type Patterns = (regex::Regex, regex::Regex, regex::Regex);
    static PLACE: std::sync::OnceLock<Patterns> = std::sync::OnceLock::new();
    let (file_line, line, anchor) = PLACE.get_or_init(|| {
        (
            regex::Regex::new(r"[^\s'`()\[\]]+:\d+(:\d+)?\b").expect("a valid pattern"),
            regex::Regex::new(r"\blines? \d+(-\d+)?").expect("a valid pattern"),
            regex::Regex::new(r"#L\d+(-L?\d+)?\b").expect("a valid pattern"),
        )
    });
    let m = file_line.replace_all(message, "FILE:LINE");
    let m = anchor.replace_all(&m, "#LN");
    line.replace_all(&m, "line N").into_owned()
}

#[cfg(test)]
mod tests {
    use super::super::closed::tests::{Files, id, item, model, over, req, types};
    use super::*;

    const LINKS: &str = "  - {name: refines, from: req, to: sys, require_outgoing: true}\n  - {name: explains, from: note, to: req, review: true}\n";

    /// Per finding of a missing, suspect or obsolete link and of a key: `CODE ITEM`, introduced
    /// (`+`) or closed (`-`), and how many there are unchanged.
    fn compared(base: Files, head: Files) -> Option<(Vec<String>, usize)> {
        let f = over(base, head, &[])?.findings.unwrap();
        let said = |sign: &str, rows: &[Diagnostic]| -> Vec<String> {
            (rows.iter())
                .map(|d| {
                    let of = d.item.as_deref().unwrap_or_default();
                    format!("{sign} {} {of}", d.code.as_str())
                })
                .collect()
        };
        let mut all = said("+", &f.introduced.rows);
        all.extend(said("-", &f.closed.rows));
        all.extend((f.no_longer_asked.rows.iter()).map(|n| format!("? {}", n.reason)));
        all.sort();
        Some((all, f.unchanged))
    }

    fn named(text: String, n: usize, key: &str) -> String {
        text.replace(&format!("key=\"R-{n}\""), &format!("key=\"{key}\""))
    }

    /// An obsolete `sys`, and a note whose review of the link to `R-to` is of another text.
    fn old(n: usize) -> String {
        item(n, "sys", " obsolete=\"true\"", "Old.", &[])
    }

    fn suspect(n: usize, to: usize) -> String {
        let print = format!("reviewed=\"v2:sha256:{}\" target=", "0".repeat(64));
        item(n, "note", "", "Says.", &[&format!("explains {to}")]).replace("target=", &print)
    }

    /// <tyr-item id="0b6d9c52-6c0e-4b43-9f0c-5a4f6f9b7d21" type="unittest">
    /// Where items only got another key, no finding is introduced or closed: of a missing link,
    /// whose message names its item in a command; of a link that waits for a review and one to an
    /// obsolete item, which name both ends; also where two items swap their keys, and a key gets
    /// longer. A link to an obsolete item added beside leaves the missing link as it was.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_key_alone_changes_no_finding() {
        let m = || ("tyr-model.yaml", model(&types(), LINKS));
        let to_old = item(2, "req", "", "It shall hold.", &["refines 5"]);
        let all = [req(1), to_old.clone(), old(5), suspect(11, 1)].concat();
        let base = [m(), ("r.md", all.clone())];
        // R-1 and R-2 lack their link, R-2's leads to an obsolete item, and R-11's is suspect.
        let Some(same) = compared(&base, &[]) else {
            return;
        };
        assert_eq!(same, (vec![], 4));
        let keys = |keys: &[(usize, &str)]| {
            // `*` until all are given: a new key may be another item's old one.
            let new = |text, (n, key): &(usize, &str)| named(text, *n, &format!("*{key}"));
            (keys.iter()).fold(all.clone(), new).replace("\"*", "\"")
        };
        for head in [
            keys(&[(1, "R-1x")]),
            keys(&[(1, "Hold the car"), (2, "b"), (5, "R-50"), (11, "R-111")]),
            keys(&[(1, "R-2"), (2, "R-1"), (11, "R-5"), (5, "R-11")]),
        ] {
            let got = compared(&base, &[("r.md", head.clone())]).unwrap();
            assert_eq!(got, (vec![], 4), "{head}");
        }
        let linked = [req(1), old(5)].concat();
        let base = [m(), ("r.md", linked)];
        let more = [
            named(item(1, "req", "", "It shall hold.", &["refines 5"]), 1, "A"),
            old(5),
        ];
        let got = compared(&base, &[("r.md", more.concat())]).unwrap();
        assert_eq!(got, (vec!["+ link-to-obsolete A".to_string()], 1));
    }

    /// <tyr-item id="5c7e1f0a-93b8-4d5e-8a27-1d1f0e3c6b84" type="unittest">
    /// A finding is another one where another item has the key now: two items that swapped their
    /// keys, one repaired and one broken; an item removed, and a new one with its key and its
    /// fault; a link to an obsolete item that leads to another one of the same name. So is one on
    /// an item that shares its id with another, by its key, and one on a new value of the key
    /// that the model does not take either.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_finding_of_the_item_that_has_the_key_now_is_new() {
        let m = || ("tyr-model.yaml", model(&types(), LINKS));
        let sys = || item(4, "sys", "", "Good.", &[]);
        let linked = |n, to: &str| item(n, "req", "", "It shall hold.", &[to]);
        let one = |base: &[String], head: &[String], said: &[&str], same: usize| {
            let base = [m(), ("r.md", base.concat())];
            let Some((all, unchanged)) = compared(&base, &[("r.md", head.concat())]) else {
                return;
            };
            let all: Vec<&str> = all.iter().map(String::as_str).collect();
            assert_eq!((all.as_slice(), unchanged), (said, same), "{head:?}");
        };
        // R-1 lacks its link at both: another item each time.
        one(
            &[sys(), req(1), linked(2, "refines 4")],
            &[
                sys(),
                named(linked(1, "refines 4"), 1, "R-2"),
                named(req(2), 2, "R-1"),
            ],
            &["+ missing-outgoing-link R-1", "- missing-outgoing-link R-1"],
            0,
        );
        one(
            &[req(1)],
            &[named(req(3), 3, "R-1")],
            &["+ missing-outgoing-link R-1", "? it was removed"],
            0,
        );
        // Both lead to an obsolete R-5: the other missing link is the same one.
        one(
            &[old(5), old(6), linked(1, "refines 5")],
            &[
                named(old(5), 5, "R-6"),
                named(old(6), 6, "R-5"),
                linked(1, "refines 6"),
            ],
            &["+ link-to-obsolete R-1", "- link-to-obsolete R-1"],
            1,
        );
        // Two items with one id, of which the first is asked for its link: R-1, then R-2.
        let twin = |text: String| text.replace(&id(2), &id(1));
        one(
            &[sys(), req(1), twin(linked(2, "refines 4"))],
            &[sys(), twin(req(2)), linked(1, "refines 4")],
            &[
                "+ duplicate-id R-1",
                "+ missing-outgoing-link R-2",
                "- duplicate-id R-2",
                "- missing-outgoing-link R-1",
            ],
            0,
        );
        // One of them gone: what is left is the same.
        one(
            &[sys(), req(1), twin(linked(2, "refines 4"))],
            &[sys(), req(1)],
            &["- duplicate-id R-2"],
            1,
        );
        let strict = types().replace("type: string", "type: {type: enum, values: [\"1\"]}");
        let base = [
            ("tyr-model.yaml", model(&strict, LINKS)),
            ("r.md", named(req(1), 1, "x1")),
        ];
        let Some((all, _)) = compared(&base, &[("r.md", named(req(1), 1, "x2"))]) else {
            return;
        };
        assert_eq!(
            all,
            ["+ invalid-field-value x2", "- invalid-field-value x1"]
        );
    }

    /// <tyr-item id="8d3f6a12-5b7e-4c90-a1d4-2e9c0b7f4a36" type="unittest">
    /// An item of another project that a link or a reference leads to is told by its id too: where
    /// it, or an item here of the same key, only got another key, nothing is introduced or closed;
    /// where two swap their keys and the link leads to the other, the finding is another one.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_finding_at_a_link_to_another_project_is_of_its_item() {
        let links = "  - {name: explains, from: note, to: 'p/lib:req', review: true}\n";
        let own = format!(
            "id: p/own\nexternals: [{{id: p/lib, path: lib}}]\n{}",
            model(&types(), links)
        );
        let lib = format!("id: p/lib\nitems:\n{}", types());
        // Items 1 and 2 of the other project, both obsolete, and one here that is called R-1.
        let there = |one: &str, two: &str| {
            let old = |n| item(n, "req", " obsolete=\"true\"", "Old.", &[]);
            [named(old(1), 1, one), named(old(2), 2, two)].concat()
        };
        let here = |key: &str, to: usize| {
            let see = format!(
                "See <tyr-ref target=\"{}\" project=\"p/lib\"></tyr-ref>.",
                id(to)
            );
            let note = suspect(11, 1)
                .replace("type=\"explains\"", "project=\"p/lib\" type=\"explains\"")
                .replace(&id(1), &id(to))
                .replace("Says.", &see);
            [named(item(7, "sys", "", "Own.", &[]), 7, key), note].concat()
        };
        let base = [
            ("tyr-model.yaml", own),
            ("lib/tyr-model.yaml", lib),
            ("lib/l.md", there("R-1", "R-2")),
            ("r.md", here("R-1", 1)),
        ];
        let Some((all, same)) = compared(&base, &[]) else {
            return;
        };
        assert!(all.is_empty() && same == 3, "{all:?} {same}");
        for head in [
            [("r.md", here("R-7", 1)), ("lib/l.md", there("R-1", "R-2"))],
            [("r.md", here("R-1", 1)), ("lib/l.md", there("R-9", "R-2"))],
            [("r.md", here("R-1", 1)), ("lib/l.md", there("R-2", "R-1"))],
        ] {
            // What the reference should read changed with the key: that one is another one.
            let (mut all, _) = compared(&base, &head).unwrap();
            all.retain(|f| !f.contains("stale-ref"));
            assert!(all.is_empty(), "{all:?} {head:?}");
        }
        let other = [("r.md", here("R-1", 2)), ("lib/l.md", there("R-2", "R-1"))];
        let (all, _) = compared(&base, &other).unwrap();
        for code in ["link-to-obsolete", "ref-to-obsolete"] {
            for sign in ["+", "-"] {
                let want = format!("{sign} {code} R-11");
                assert!(all.contains(&want), "{want}: {all:?}");
            }
        }
    }

    /// <tyr-item id="e2a4b7d9-0f5c-4c1b-b8e6-7a3d2c1f9e05" type="unittest">
    /// Findings that read the same are counted: where a link stood twice in an item and stands there
    /// five times now, three are introduced, and the other way round three are closed.
    /// <tyr-link type="verifies" target="c109c155-f76f-40c4-abea-c8192dbf0b78"></tyr-link>
    /// </tyr-item>
    #[test]
    fn findings_that_read_the_same_are_counted() {
        let m = || ("tyr-model.yaml", model(&types(), LINKS));
        let times = |n: usize| {
            let links = vec!["explains 1"; n];
            [req(1), item(11, "note", "", "Says.", &links)].concat()
        };
        for (from, to, sign) in [(2, 5, "+"), (5, 2, "-")] {
            let base = [m(), ("r.md", times(from))];
            let Some((all, _)) = compared(&base, &[("r.md", times(to))]) else {
                return;
            };
            assert_eq!(all, vec![format!("{sign} duplicate-link R-11"); 3]);
        }
    }
}
