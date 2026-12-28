//! `tyr delete`: remove items that nothing refers to, such as samples or drafts that were
//! never released.
//!
//! A released item is retired with `obsolete` instead, so that its key is not handed out
//! again and its history stays readable. `delete` refuses an item that any item of a loaded
//! project links to, unless that item is deleted in the same call, and says which, since
//! those links would then lead nowhere. It refuses as well an item that a reference, a
//! list or a table of the project names, saying where, unless `force`: those then dangle,
//! and the answer's findings say so. Several items are deleted all or nothing, in
//! whatever order: links and references between them do not count.
//!
//! One of several items with the same id (a copy, or a merge that kept an item in two
//! places) is named by its place, `FILE:LINE`; what links to the id then leads to the one
//! that stays, so nothing refuses it.

use serde::{Deserialize, Serialize};

use super::{ItemSummary, Workspace};
use crate::edit::Which;
use crate::graph::ItemRef;
use crate::{Result, bail};

#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct DeleteArgs {
    /// The items, one or a list; `FILE:LINE`: one of two with one id.
    #[serde(alias = "item", deserialize_with = "super::one_or_many")]
    #[schemars(with = "Vec<String>")]
    pub items: Vec<String>,
    /// The items' `hash`es as last read, in order.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        deserialize_with = "super::one_or_many"
    )]
    #[schemars(with = "Vec<String>")]
    pub expected: Vec<String>,
    /// Delete though references, lists or tables name them (they then dangle); links still
    /// refuse.
    #[serde(default)]
    pub force: bool,
    /// Keep each item's text as prose; only its tags, fields and links go.
    #[serde(default)]
    pub keep_text: bool,
}

/// With `keep_text`: where an item's text now stands as the document's prose.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct KeptText {
    /// The item it was: key, else short id.
    pub item: String,
    pub file: String,
    pub line: usize,
    pub end_line: usize,
    /// The heading the text starts with, which stays (also one `create` added).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub heading: Option<String>,
}

/// Where another item with the id of a deleted one stays.
#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct Stays {
    /// The place the deleted one had, `file:line`.
    pub deleted: String,
    /// Where the other is now.
    pub file: String,
    pub line: usize,
}

#[derive(Debug, Clone, Serialize, schemars::JsonSchema)]
pub struct DeleteResult {
    /// The items as they were.
    pub deleted: Vec<ItemSummary>,
    /// For one of several items with the same id: the one that stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stays: Vec<Stays>,
    /// Files that held nothing else and were removed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files_removed: Vec<String>,
    /// With `keep_text`: each item's text, where it stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptText>,
    /// What the write changed in the check about the items and documents around the
    /// deleted ones (linked to them, or naming them in a reference), one line each as
    /// `check` prints it without the place: a `dangling-ref` with `force`, a coverage gap.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub findings: Vec<String>,
}

/// Whether `it` is in a source file, whose items `delete` leaves to who edits the code.
fn in_source(ws: &Workspace, it: &crate::scan::Item) -> bool {
    !(ws.project().model.file_type_for(&it.path)).is_some_and(|ft| ft.is_markdown())
}

pub fn run(ws: &mut Workspace, args: &DeleteArgs) -> Result<DeleteResult> {
    ws.require_write("delete items")?;
    if args.items.is_empty() {
        bail!(InvalidInput, "name the items to delete");
    }
    if !args.expected.is_empty() && args.expected.len() != args.items.len() {
        bail!(
            InvalidInput,
            "expected has {} hashes for {} items: give one per item, in order",
            args.expected.len(),
            args.items.len()
        );
    }
    let mut set: Vec<usize> = Vec::new();
    for (n, r) in args.items.iter().enumerate() {
        let i = match ws.resolve_place(r)? {
            Some(i) => i,
            None => ws.resolve_own(r, "delete")?,
        };
        ws.check_expected(i, args.expected.get(n).map(String::as_str))?;
        if ws.item(i).id.is_empty() {
            bail!(InvalidInput, "{r} has no id; assign ids first");
        }
        // Said before anything else: no `--force` gets such an item deleted.
        if in_source(ws, ws.item(i)) {
            bail!(
                InvalidInput,
                "{r} is in a source file: items in source files are deleted by editing the comment; delete removes Markdown items"
            );
        }
        if !set.contains(&i) {
            set.push(i);
        }
    }
    // Links and references to an id that another item keeps lead to that one.
    let stays = |i: usize| {
        let items = &ws.project().items;
        ws.place_in_file(i)?;
        (0..items.len()).find(|j| items[*j].id == items[i].id && !set.contains(j))
    };
    let mut kept_ids: Vec<(String, String)> = Vec::new();
    let mut last: Vec<usize> = Vec::new();
    for &i in &set {
        match stays(i) {
            Some(_) => kept_ids.push((ws.item(i).id.clone(), ws.item(i).location())),
            None => last.push(i),
        }
    }
    let w = ws.snapshot().world();
    let mut refused: Vec<String> = Vec::new();
    // Whether all that link could go in the same call.
    let mut together = true;
    for &i in &last {
        let from: Vec<String> = w
            .edges(ItemRef::local(i))
            .into_iter()
            .filter(|e| !e.outgoing && e.other != ItemRef::local(i))
            .filter(|e| !(e.other.is_local() && set.contains(&e.other.item)))
            .map(|e| {
                let name = ws.name_across(e.other);
                if !e.other.is_local() {
                    together = false;
                    return name;
                }
                let it = ws.item(e.other.item);
                match in_source(ws, it) {
                    true => {
                        together = false;
                        format!("{name} in the source file {}", it.file)
                    }
                    false => name,
                }
            })
            .collect();
        if !from.is_empty() {
            refused.push(format!(
                "{} is linked from {}",
                name(ws.summary(i)),
                from.join(", ")
            ));
        }
    }
    if !refused.is_empty() {
        let them = match together {
            true => " delete them together (`tyr delete ITEM ITEM`),",
            false => "",
        };
        bail!(
            NotAllowed,
            "{}: unlink those first,{them} or retire it (`tyr obsolete ITEM`)",
            refused.join("; ")
        );
    }
    let ids: Vec<&str> = set.iter().map(|&i| ws.item(i).id.as_str()).collect();
    if !args.force {
        let mut named: Vec<String> = Vec::new();
        let mut removes: Vec<String> = Vec::new();
        for &i in &last {
            let me = name(ws.summary(i));
            let mut at: Vec<String> = Vec::new();
            for r in crate::refs::referrers(&w, ItemRef::local(i)) {
                if r.item.is_some_and(|j| set.contains(&j)) {
                    continue;
                }
                let place = format!("{}:{}", r.file, r.line);
                if !at.contains(&place) {
                    at.push(place);
                }
                let from = match r.item {
                    Some(j) => name(ws.summary(j)),
                    None => r.file.clone(),
                };
                let cmd = format!("`tyr ref {from} --remove {me}`");
                if !removes.contains(&cmd) {
                    removes.push(cmd);
                }
            }
            if !at.is_empty() {
                named.push(format!("{me} is named at {}", at.join(", ")));
            }
        }
        if !named.is_empty() {
            bail!(
                NotAllowed,
                "{}: remove those references first ({}), or delete anyway, leaving them dangling (`tyr delete {} --force`)",
                named.join("; "),
                removes.join(", "),
                args.items.join(" ")
            );
        }
    }
    // The items and documents around the deleted ones, whose check the write changes.
    let mut around: Vec<String> = kept_ids.iter().map(|(id, _)| id.clone()).collect();
    let mut files: Vec<String> = Vec::new();
    for &i in &set {
        let (n, f) = ws.neighbours(i);
        for x in n {
            if !ids.contains(&x.as_str()) && !around.contains(&x) {
                around.push(x);
            }
        }
        for x in f {
            if !files.contains(&x) {
                files.push(x);
            }
        }
    }
    let deleted: Vec<ItemSummary> = set.iter().map(|&i| ws.summary(i)).collect();
    // Opened as another project's external: that project's links to them count too.
    let named: Vec<(String, String)> = (deleted.iter())
        .map(|s| {
            (
                s.id.clone(),
                s.key.clone().unwrap_or_else(|| s.short_id.clone()),
            )
        })
        .collect();
    let mut before = ws.findings_around(&around, &files)?;
    before.extend(ws.home_findings(&named));
    let targets: Vec<(std::path::PathBuf, String, String, Option<usize>)> = set
        .iter()
        .zip(&deleted)
        .map(|(&i, s)| {
            (
                ws.item(i).path.clone(),
                ws.item(i).id.clone(),
                s.file.clone(),
                ws.place_in_file(i),
            )
        })
        .collect();
    let model = ws.project().model.clone();
    let paths: std::collections::BTreeSet<_> = targets.iter().map(|(path, ..)| path).collect();
    for path in paths {
        crate::edit::writable(&model, path)?;
    }
    // How each stands in its file, said before the first is gone and the lines move.
    if targets.len() > 1 {
        for (path, id, _, nth) in &targets {
            let which = Which { id, nth: *nth };
            crate::edit::check_deletable(&model, path, which, args.keep_text)?;
        }
    }
    let mut files_removed = Vec::new();
    let mut kept = Vec::new();
    // Top down in each file, so that each kept text's lines are where it ends up.
    let mut order: Vec<usize> = (0..targets.len()).collect();
    order.sort_by_key(|&k| (targets[k].2.clone(), deleted[k].line));
    ws.together(|ws| {
        // How many are gone from each file, which the places of those below count.
        let mut gone: std::collections::HashMap<&str, usize> = std::collections::HashMap::new();
        for ((path, id, file, nth), s) in order.iter().map(|&k| (&targets[k], &deleted[k])) {
            let above = gone.entry(file).or_default();
            let which = Which {
                id,
                nth: nth.map(|n| n - *above),
            };
            *above += 1;
            let done = if args.keep_text {
                crate::edit::unwrap_item(&model, path, which).map(|k| {
                    if let Some((line, end_line, heading)) = k {
                        kept.push(KeptText {
                            item: name(s.clone()),
                            file: file.clone(),
                            line,
                            end_line,
                            heading,
                        });
                    }
                    false
                })
            } else {
                crate::edit::delete_item(&model, path, which)
            };
            if done? {
                files_removed.push(file.clone());
            }
        }
        crate::edit::written();
        ws.refresh_written()
    })?;
    // A document the deletion removed has nothing left to report.
    files.retain(|f| !files_removed.contains(f));
    let mut after = ws.findings_around(&around, &files)?;
    after.extend(ws.home_findings(&named));
    let mut findings = super::new_findings(&before, after);
    // An id that another item keeps still leads somewhere.
    let gone: Vec<(String, String)> = (named.into_iter())
        .filter(|(id, _)| !ws.graph().by_id.contains_key(id))
        .collect();
    findings.extend(ws.findings_of_users(&gone));
    let stays = (kept_ids.into_iter())
        .filter_map(|(id, deleted)| {
            let it = ws.project().items.iter().find(|it| it.id == id)?;
            Some(Stays {
                deleted,
                file: it.file.clone(),
                line: it.line,
            })
        })
        .collect();
    Ok(DeleteResult {
        deleted,
        stays,
        files_removed,
        kept,
        findings,
    })
}

fn name(s: ItemSummary) -> String {
    s.key.unwrap_or(s.short_id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;

    fn item(n: u32, id: u32, text: &str) -> String {
        format!(
            "```xml tyr\n<tyr-item id=\"8aa15014-0a1b-4c2d-8e3f-00000000000{id}\" type=\"req\">\n```\n\n### Item {n}\n\n{text}\n\n```xml tyr\n<tyr-field name=\"key\">R-{id}</tyr-field>\n</tyr-item>\n```\n"
        )
    }

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
        let d = tempfile::tempdir().unwrap();
        let model = concat!(
            "items:\n  - name: req\n    files: [markdown, rust]\n    fields:\n",
            "      - {name: key, type: string, unique: true}\n",
            "links:\n  - {name: refines, from: req, to: req}\n",
        );
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        for (f, text) in files {
            std::fs::write(d.path().join(f), text).unwrap();
        }
        let ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        (d, ws)
    }

    fn delete(ws: &mut Workspace, items: &[&str], keep_text: bool) -> Result<DeleteResult> {
        let args = DeleteArgs {
            items: items.iter().map(|s| s.to_string()).collect(),
            expected: Vec::new(),
            force: false,
            keep_text,
        };
        run(ws, &args)
    }

    /// <tyr-item id="20b62f35-90a7-4a29-aba2-b1e5e0c09cf6" type="unittest">
    /// A refusal offers to delete the linking items along only where all of them can be: one in a
    /// source file is named with its file instead.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn together_only_where_all_can_go() {
        let d = tempfile::tempdir().unwrap();
        let write = |f: &str, t: &str| std::fs::write(d.path().join(f), t).unwrap();
        write(
            "tyr-model.yaml",
            "items:\n  - name: req\nlinks:\n  - {name: refines, from: req, to: req}\n",
        );
        let id = |n: usize| format!("0000000{n}-0000-4000-8000-000000000000");
        let link = format!(
            "<tyr-link type=\"refines\" target=\"{}\"></tyr-link>",
            id(1)
        );
        write(
            "a.md",
            &format!(
                "<tyr-item id=\"{}\" type=\"req\">\nOne\n</tyr-item>\n\n<tyr-item id=\"{}\" type=\"req\">\nTwo\n{link}\n</tyr-item>\n",
                id(1),
                id(2)
            ),
        );
        let refused = || {
            let mut ws = Workspace::open(d.path(), crate::api::Access::ReadWrite).unwrap();
            delete(&mut ws, &[&id(1)], false).unwrap_err().message
        };
        assert!(refused().contains("delete them together"), "{}", refused());
        write(
            "t.rs",
            &format!(
                "/// <tyr-item id=\"{}\" type=\"req\">\n/// Three\n/// {link}\n/// </tyr-item>\nfn t() {{}}\n",
                id(3)
            ),
        );
        let said = refused();
        assert!(said.contains(" in the source file t.rs"), "{said}");
        assert!(!said.contains("delete them together"), "{said}");
    }

    /// <tyr-item id="3f7d81c6-9b25-4e0a-a6d4-52c0e8b1974a" type="unittest">
    /// `delete FILE:LINE` takes the one of two items with the same id that is there, and
    /// never the other: the first or the second, equal or not, in one file and in two, with
    /// `\r\n` line ends and with `keep_text`, though another item links to the id and names
    /// it; both are refused together then. The answer says where the other stays.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// </tyr-item>
    #[test]
    fn one_of_two_copies_by_its_place() {
        let (one, other) = (item(1, 1, "The first."), item(3, 3, "Another."));
        let user = item(2, 2, "See <tyr-ref target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\">R-1</tyr-ref>.")
            .replace(
                "</tyr-item>",
                "<tyr-link type=\"refines\" target=\"8aa15014-0a1b-4c2d-8e3f-000000000001\"/>\n</tyr-item>",
            );
        for (nl, same) in [("\n", true), ("\n", false), ("\r\n", true), ("\r\n", false)] {
            let copy = match same {
                true => one.clone(),
                false => item(1, 1, "The copy, edited."),
            };
            let crlf = |t: String| t.replace('\n', nl);
            let head = crlf("# Doc\n\n".to_string());
            let [one, other, user, copy] =
                [&one, &other, &user, &copy].map(|t| crlf(format!("{t}\n")));
            // In one file and in two: the texts, where each copy is, and what is left
            // without it.
            let in_one = format!("{head}{one}{other}{copy}{user}");
            let line = |text: &str, at: usize| text[..at].matches('\n').count() + 2;
            let second = head.len() + one.len() + other.len();
            let a = format!("{head}{one}{user}");
            let b = format!("{head}{other}{copy}");
            let two = [
                ("a.md", line(&a, head.len())),
                ("b.md", line(&b, head.len() + other.len())),
            ];
            let one_file = [
                ("a.md", line(&in_one, head.len())),
                ("a.md", line(&in_one, second)),
            ];
            let left_in_one = [
                format!("{head}{other}{copy}{user}"),
                format!("{head}{one}{other}{user}"),
            ];
            let left_in_two = [
                (format!("{head}{user}"), b.clone()),
                (a.clone(), format!("{head}{other}")),
            ];
            for k in [0, 1] {
                // Any line of the item: its fences, its tags, its text.
                for within in [-1i64, 0, 4, 6, 10] {
                    let (d, mut ws) = project(&[("a.md", &in_one)]);
                    let (f, at) = one_file[k];
                    let place = format!("{f}:{}", at as i64 + within);
                    let r = delete(&mut ws, &[&place], false).unwrap();
                    let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
                    assert_eq!(now, left_in_one[k], "{place}");
                    assert_eq!(r.stays.len(), 1);
                    assert_eq!(r.stays[0].deleted, format!("{f}:{at}"));
                    let stays = &r.stays[0];
                    assert_eq!(
                        ws.resolve_place(&format!("{}:{}", stays.file, stays.line))
                            .unwrap(),
                        ws.resolve("R-1").ok()
                    );
                }
                let (d, mut ws) = project(&[("a.md", &a), ("b.md", &b)]);
                let place = format!("{}:{}", two[k].0, two[k].1);
                delete(&mut ws, &[&place], false).unwrap();
                let read = |f: &str| std::fs::read_to_string(d.path().join(f)).unwrap();
                let left = (read("a.md"), read("b.md"));
                // A blank line at a file's end goes with its last item.
                let trimmed =
                    |t: &(String, String)| (t.0.trim_end().to_string(), t.1.trim_end().to_string());
                assert_eq!(trimmed(&left), trimmed(&left_in_two[k]), "{place}");

                let (d, mut ws) = project(&[("a.md", &in_one)]);
                let place = format!("a.md:{}", one_file[k].1);
                let r = delete(&mut ws, &[&place], true).unwrap();
                assert_eq!(r.kept.len(), 1);
                let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
                assert_eq!(now.matches("<tyr-item").count(), 3);
                let (first, last) = (if k == 0 { &copy } else { &one }, now.find("<tyr-item"));
                assert!(now.contains(first.trim_end()), "{now}");
                assert!(last.is_some());
            }
            // Both: nothing would be left of what R-2 links to.
            let (d, mut ws) = project(&[("a.md", &in_one)]);
            let places = one_file.map(|(f, at)| format!("{f}:{at}"));
            let e = delete(&mut ws, &[&places[0], &places[1]], false).unwrap_err();
            assert!(e.message.contains("is linked from R-2"), "{}", e.message);
            let user_at = format!("a.md:{}", line(&in_one, second + copy.len()));
            let r = delete(&mut ws, &[&places[1], &user_at, &places[0]], false).unwrap();
            assert_eq!((r.deleted.len(), r.stays.len()), (3, 0));
            let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
            assert_eq!(now.trim_end(), format!("{head}{other}").trim_end());
        }
    }

    /// <tyr-item id="b81e6d42-07fa-4c93-8d1b-6e5f29a3c70d" type="unittest">
    /// What a place names: a line with the tags of two items is refused with the lines of
    /// each, copies that share a tag block come apart, a line without an item is not found,
    /// an item in a source file stays refused, the hash expected is the copy's own, and the
    /// check names the command for each of the two that can be deleted, saying in what they
    /// differ.
    /// <tyr-link type="verifies" target="efb3af5d-7dd1-47d4-bb5d-b876a0350ade"></tyr-link>
    /// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_place_names() {
        let two = format!("# Doc\n\n{}\n{}", item(1, 1, "A."), item(1, 1, "B."))
            .replace("</tyr-item>\n```\n\n```xml tyr\n", "</tyr-item>\n");
        let (d, mut ws) = project(&[("a.md", &two)]);
        let copies: Vec<usize> = (two.lines().enumerate())
            .filter(|(_, l)| l.starts_with("<tyr-item"))
            .map(|(n, _)| n + 1)
            .collect();
        let as_shown = format!("a.md:{}-{}", copies[1], copies[1] + 9);
        assert_eq!(ws.resolve_place(&as_shown).unwrap(), Some(1));
        // The fences around the shared block are lines between one item's tags.
        for (line, item) in [(copies[1] - 1, 0), (copies[1], 1), (copies[1] + 1, 1)] {
            let found = ws.resolve_place(&format!("a.md:{line}")).unwrap();
            assert_eq!(found, Some(item), "{line}");
        }
        let (_d, joined) = project(&[(
            "a.md",
            &two.replace("</tyr-item>\n<tyr-item", "</tyr-item><tyr-item"),
        )]);
        let e = joined.resolve_place(&format!("a.md:{}", copies[1] - 1));
        let e = e.unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Ambiguous);
        let lines = format!("a.md:{}, a.md:{}", copies[0], copies[1] - 1);
        assert!(e.message.ends_with(&lines), "{}", e.message);
        for place in ["a.md:1", "a.md:999", "a.md:0"] {
            let e = delete(&mut ws, &[place], false).unwrap_err();
            assert_eq!(e.message, format!("no item at {place}"));
        }
        let e = delete(&mut ws, &["b.md:1"], false).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::NotFound);
        let found = |ws: &Workspace| -> Vec<String> {
            crate::check::check(&ws.snapshot().world())
                .into_iter()
                .filter(|d| d.code == crate::diagnostic::Code::DuplicateId)
                .map(|d| d.message)
                .collect()
        };
        let says = format!(
            "id 8aa15014 is also used at a.md:{0}, and the two differ in text: carry over what \
             you need to the one you keep, run `tyr check` again, since that moves lines, then delete the other (`tyr delete a.md:{1}` or `tyr delete a.md:{0}`), or give this one an id of its own",
            copies[0], copies[1]
        );
        assert!(found(&ws)[0].starts_with(&says), "{:?}", found(&ws));
        // The hash is that of the copy named, not of the other.
        let hashes: Vec<String> = ws.project().items.iter().map(|i| i.hash()).collect();
        let mut args = DeleteArgs {
            items: vec![format!("a.md:{}", copies[1])],
            expected: vec![hashes[0].clone()],
            force: false,
            keep_text: false,
        };
        assert_eq!(
            run(&mut ws, &args).unwrap_err().kind,
            crate::ErrorKind::Conflict
        );
        args.expected = vec![hashes[1].clone()];
        run(&mut ws, &args).unwrap();
        let now = std::fs::read_to_string(d.path().join("a.md")).unwrap();
        assert_eq!(now, format!("# Doc\n\n{}", item(1, 1, "A.")));

        let code = "// <tyr-item id=\"8aa15014-0a1b-4c2d-8e3f-000000000001\" type=\"req\" key=\"R-1\">\n// In code.\n// </tyr-item>\nfn a() {}\n";
        let (_d, mut ws) = project(&[("a.md", &item(1, 1, "A.")), ("b.rs", code)]);
        let e = delete(&mut ws, &["b.rs:1"], false).unwrap_err();
        assert!(e.message.contains("is in a source file"), "{}", e.message);
        assert!(
            found(&ws)[0].contains("then delete the other (`tyr delete a.md:2`), or"),
            "{:?}",
            found(&ws)
        );
        let r = delete(&mut ws, &["a.md:2"], false).unwrap();
        assert_eq!(r.files_removed, ["a.md"]);
    }
}
