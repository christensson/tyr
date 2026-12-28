//! Where an item goes in a file: under a heading, next to an item or above code, for
//! `create` and `move`, and for the front ends that offer the places ([`outline`]).

use std::path::Path;

pub use crate::edit::places::{
    At, Chapter, ChapterArgs, ChapterAt, ChapterOf, ChapterPlace, ChapterPlaces, Code, Heading,
    Outline, Part, Place, PlaceArgs, Stays, is_title, told_apart,
};

use super::Workspace;
use super::wire::ForNew;
use crate::model::Direction;
use crate::{Error, ErrorKind, Result, bail};

/// The document or source file `file` (as an argument names it) as the places an item can go
/// to: its headings with what stands under each, or its code with the items above it, their
/// words, and [`Outline::places`]. Refused where nothing can go: a file that is not written
/// ([`crate::edit::writable`]).
pub fn outline(ws: &Workspace, file: &str) -> Result<Outline> {
    let (path, _) = super::document::rel_file(ws, file)?;
    crate::edit::writable(&ws.project().model, &path)?;
    outline_now(ws, file)
}

/// [`outline`] to find a place chosen before: also of a file that is not written any more, so
/// that the write says why, not that the place is gone.
pub fn outline_now(ws: &Workspace, file: &str) -> Result<Outline> {
    let (path, rel) = super::document::rel_file(ws, file)?;
    // Refused as `doc` refuses it: a link to a file outside the project.
    super::document::read(ws.project(), &rel)?;
    crate::edit::places::outline(&ws.project().model, &path)
}

/// Where a new item starts in the source file `o`, for both UIs to offer first: beside the
/// item it is to go after, or the last of its type in the file downstream of the same item,
/// above the next test without an item when that one stands at a test, else after it; with
/// none beside it above the first test without an item, unless the file's items of the type
/// stand at none; else at the end. `None` in a Markdown document.
pub fn start(ws: &Workspace, o: &Outline, new: &ForNew) -> Option<At> {
    if !o.source {
        return None;
    }
    let (project, graph) = (ws.project(), ws.graph());
    let of_type = || {
        (project.items.iter().enumerate()).filter(|(_, it)| {
            it.file == o.file && it.item_type == new.item_type && !it.obsolete && !it.id.is_empty()
        })
    };
    let parent = (new.down.as_ref()).and_then(|id| graph.by_id.get(id));
    let sibling = parent.and_then(|&p| {
        let below = graph.neighbours(project, p, Direction::Down);
        let below: std::collections::HashSet<usize> = below.iter().map(|e| e.other).collect();
        of_type().filter(|(i, _)| below.contains(i)).last()
    });
    let beside = (new.after.as_deref()).filter(|id| o.find(id).is_some());
    Some(match beside.or(sibling.map(|(_, it)| it.id.as_str())) {
        Some(id) => (o.next_test(Some(id)).filter(|_| o.at_test(id)))
            .unwrap_or_else(|| At::After(id.to_string())),
        None => {
            let mut held = of_type().peekable();
            let tests = held.peek().is_none() || held.any(|(_, it)| o.at_test(&it.id));
            (o.next_test(None).filter(|_| tests)).unwrap_or(At::End)
        }
    })
}

/// The arguments that say where, checked together: `under` with `first` and `line`.
pub(super) fn check_args(under: Option<&str>, first: bool, beside: &[(&str, bool)]) -> Result<()> {
    if under.is_none() {
        if first {
            bail!(
                InvalidInput,
                "`first` goes with `under`: right below that heading; to put an item before another, use `before`"
            );
        }
        return Ok(());
    }
    if let Some((n, _)) = beside.iter().find(|(_, given)| *given) {
        bail!(InvalidInput, "give `under` or `{n}`, not both");
    }
    Ok(())
}

/// The heading `under` names in the document at `path`.
pub(super) fn heading(
    ws: &Workspace,
    path: &Path,
    under: &str,
    line: Option<usize>,
) -> Result<Heading> {
    let outline = crate::edit::places::outline(&ws.project().model, path)?;
    outline
        .heading(under, line)
        .cloned()
        .map_err(|e| match (e.kind, ws.resolve_any(under)) {
            (ErrorKind::NotFound, Ok(i)) if line.is_none() => {
                let name = ws.summary_ref(i).name();
                Error::new(
                    ErrorKind::InvalidInput,
                    format!(
                        "{name} is an item, not a heading: put the item `after` or `before` it"
                    ),
                )
            }
            _ => e,
        })
}

/// `e`, that no item is `name`, saying so when `name` is a heading of the document `path`.
pub(super) fn or_heading(ws: &Workspace, e: Error, name: &str, path: Option<&Path>) -> Error {
    if e.kind != ErrorKind::NotFound {
        return e;
    }
    let outline = path.and_then(|p| crate::edit::places::outline(&ws.project().model, p).ok());
    let is_heading =
        |o: &Outline| !matches!(o.heading(name, None), Err(e) if e.kind != ErrorKind::Ambiguous);
    match outline.filter(is_heading) {
        Some(o) => Error::new(
            e.kind,
            format!(
                "{}; it is a heading of {}: `--under` puts an item there",
                e.message, o.file
            ),
        ),
        None => e,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;

    /// <tyr-item id="e705f095-5873-4bf6-ad55-a206f58f8568" type="unittest">
    /// A new item starts above the next test without an item: below the one it goes after, or below
    /// the last test of the same requirement; right after an item that stands at no test; with no
    /// item beside it above the first such test, but at the end where the file's items of its type
    /// stand at none, obsolete ones aside, and where every test has one. Of a Markdown document
    /// nothing is said.
    /// <tyr-link type="verifies" target="446b97cf-e71b-4b19-9d94-9b3194a766bb"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_item_starts_at_the_next_test() {
        let d = tempfile::tempdir().unwrap();
        let model = "items:\n  - {name: req}\n  - {name: part}\n  - {name: test}\nlinks:\n  - {name: verifies, from: test, to: req}\n  - {name: meets, from: part, to: req}\n";
        let id = |k: &str| format!("{k:0>8}-0000-4000-8000-000000000001");
        let item = |k: &str, ty: &str, rest: &str, link: &str, to: &str| {
            let link = match link {
                "" => String::new(),
                l => format!("// <tyr-link type=\"{l}\" target=\"{}\"/>\n", id(to)),
            };
            format!(
                "// <tyr-item id=\"{}\" type=\"{ty}\"{rest}>\n// {k}\n{link}// </tyr-item>\n",
                id(k)
            )
        };
        let test = |n: &str| format!("#[test]\nfn {n}() {{}}\n\n");
        let reqs =
            [("a1", "req"), ("a2", "req")].map(|(k, t)| item(k, t, "", "", "").replace("// ", ""));
        let rs = [
            test("one"),
            item("b1", "test", "", "verifies", "a1") + &test("two"),
            item("b2", "part", "", "meets", "a1") + "struct S;\n\n",
            test("three"),
            item("b3", "test", "", "verifies", "a1") + &test("four"),
            test("five"),
        ]
        .concat();
        let parts = [
            item("c1", "part", "", "meets", "a2") + "struct S;\n\n",
            item("c2", "test", " obsolete=\"true\"", "", "") + "struct T;\n\n",
            test("six"),
        ]
        .concat();
        let full = item("d1", "test", "", "verifies", "a2") + &test("seven");
        for (file, text) in [
            ("tyr-model.yaml", model.to_string()),
            ("a.md", reqs.concat()),
            ("a.rs", rs),
            ("b.rs", parts),
            ("c.rs", full),
        ] {
            std::fs::write(d.path().join(file), text).unwrap();
        }
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let said = |file: &str, ty: &str, after: Option<&str>, down: Option<&str>| {
            let path = ws.project().model.root.join(file);
            let o = outline(&ws, &path.to_string_lossy()).unwrap();
            let new = ForNew {
                item_type: ty.to_string(),
                after: after.map(id),
                down: down.map(id),
            };
            let at = start(&ws, &o, &new)?;
            Some(o.place(&at).unwrap().text)
        };
        for (file, ty, after, down, want) in [
            ("a.rs", "", Some("b1"), None, "above fn three"),
            ("a.rs", "", Some("b3"), None, "above fn five"),
            ("a.rs", "", Some("b2"), None, "after 000000b2"),
            ("a.rs", "test", None, Some("a1"), "above fn five"),
            ("a.rs", "test", None, Some("a2"), "above fn one"),
            ("a.rs", "test", None, None, "above fn one"),
            ("a.rs", "part", None, Some("a1"), "after 000000b2"),
            ("a.rs", "part", None, Some("a2"), "at the end of a.rs"),
            ("b.rs", "part", None, None, "at the end of b.rs"),
            ("b.rs", "test", None, None, "above fn six"),
            ("c.rs", "", Some("d1"), None, "after 000000d1"),
            ("c.rs", "test", None, None, "at the end of c.rs"),
        ] {
            let got = said(file, ty, after, down);
            assert_eq!(got.as_deref(), Some(want), "{file} {ty} {after:?} {down:?}");
        }
        assert_eq!(said("a.md", "req", Some("a1"), None), None);
    }
}
