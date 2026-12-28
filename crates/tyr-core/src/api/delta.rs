//! What changed between two snapshots of a project, by item id and hash (ADR 0022):
//! whoever refreshed them, a long-running front end learns which items were added,
//! changed (also moved to another file) and removed, and in which files.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{ExternalState, Snapshot};
use crate::scan::{Document, Project};

/// Items by id (hash, file, line), and the hashes of items without an id by file.
type Index<'a> = (
    BTreeMap<&'a str, (String, &'a str, usize)>,
    BTreeMap<&'a str, Vec<String>>,
);

/// The items of the opened project that differ between two snapshots, by id; items
/// without an id count by their file only.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Delta {
    pub added: Vec<String>,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
    /// The files whose items changed, were added or removed, old and new place of a moved
    /// item, and those of documents added, removed or changed (their title or
    /// `<tyr-doc>`), sorted.
    pub files: Vec<String>,
}

impl Delta {
    pub fn between(old: &Snapshot, new: &Snapshot) -> Delta {
        // One state, or one read back the same (ADR 0030): nothing differs.
        if std::sync::Arc::ptr_eq(&old.memo, &new.memo) {
            return Delta::default();
        }
        // id → (hash, file, line); items without an id by file.
        fn index(s: &Snapshot) -> Index<'_> {
            let mut ids: BTreeMap<&str, (String, &str, usize)> = BTreeMap::new();
            let mut anonymous: BTreeMap<&str, Vec<String>> = BTreeMap::new();
            for it in &s.project.items {
                if it.id.is_empty() {
                    anonymous
                        .entry(it.file.as_str())
                        .or_default()
                        .push(it.hash());
                } else {
                    ids.insert(it.id.as_str(), (it.hash(), it.file.as_str(), it.line));
                }
            }
            (ids, anonymous)
        }
        let (a, a_anon) = index(old);
        let (b, b_anon) = index(new);
        let mut d = Delta::default();
        let mut files: BTreeSet<&str> = BTreeSet::new();
        for (id, (hash, file, line)) in &a {
            match b.get(id) {
                None => {
                    d.removed.push(id.to_string());
                    files.insert(file);
                }
                Some((h, f, l)) if h != hash || f != file || l != line => {
                    // A line that moved alone is no change of the item, but its file
                    // changed above it: the file counts, the item does not.
                    if h != hash || f != file {
                        d.changed.push(id.to_string());
                    }
                    files.insert(file);
                    files.insert(f);
                }
                Some(_) => {}
            }
        }
        for (id, (_, file, _)) in &b {
            if !a.contains_key(id) {
                d.added.push(id.to_string());
                files.insert(file);
            }
        }
        for (file, hashes) in a_anon.iter().chain(&b_anon) {
            if a_anon.get(file) != b_anon.get(file) || hashes.is_empty() {
                files.insert(file);
            }
        }
        // Documents are no items (ADR 0024): one added, removed, or with another id,
        // title or `<tyr-doc>` (its fields, layout) counts by its file.
        type Doc<'a> = (&'a str, &'a str, Option<&'a [(String, String)]>);
        fn docs(s: &Snapshot) -> BTreeMap<&str, Doc<'_>> {
            (s.project.docs.iter())
                .map(|d| {
                    let attrs = d.tag.as_ref().map(|t| t.attrs.as_slice());
                    (d.key.as_str(), (d.id.as_str(), d.title.as_str(), attrs))
                })
                .collect()
        }
        let (a_docs, b_docs) = (docs(old), docs(new));
        for (key, doc) in a_docs.iter().chain(&b_docs) {
            if a_docs.get(key) != Some(doc) || b_docs.get(key) != Some(doc) {
                files.insert(key);
            }
        }
        d.files = files.into_iter().map(str::to_string).collect();
        d
    }

    /// No item changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty()
            && self.changed.is_empty()
            && self.removed.is_empty()
            && self.files.is_empty()
    }
}

/// The ids of the external projects `new` reads otherwise than `old`: their items, documents
/// or model differ, one can be loaded now, can't any more, or for another reason, or its copy
/// is something else against the version `new`'s model names of it (ADR 0058). What an
/// opened project's own [`Delta`] leaves out, though its links and its check may differ by it.
pub fn externals_changed(old: &Snapshot, new: &Snapshot) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    for e in &new.externals {
        let was = old.external(&e.id);
        let named = |e: &super::External| e.version.as_ref().map(|j| j.named.clone());
        let same = match (was.map(|o| &o.state), &e.state) {
            (Some(ExternalState::Loaded(a)), ExternalState::Loaded(b)) => {
                reads_the_same(&a.project, &b.project)
            }
            (Some(ExternalState::Unavailable(a)), ExternalState::Unavailable(b)) => a == b,
            _ => false,
        };
        if !same || was.and_then(named) != named(e) {
            ids.push(e.id.clone());
        }
    }
    let gone = old
        .externals
        .iter()
        .filter(|e| new.external(&e.id).is_none());
    ids.extend(gone.map(|e| e.id.clone()));
    ids
}

/// Whether a project that uses `a` finds the same in `b`. A document's fields count too: an
/// item's derived fields may read them.
fn reads_the_same(a: &std::sync::Arc<Project>, b: &std::sync::Arc<Project>) -> bool {
    std::sync::Arc::ptr_eq(a, b)
        || (a.model.reads_as(&b.model)
            && a.items.len() == b.items.len()
            && a.docs.len() == b.docs.len()
            && (a.items.iter().zip(&b.items))
                .all(|(x, y)| x.id == y.id && x.file == y.file && x.hash() == y.hash())
            && (a.docs.iter().zip(&b.docs)).all(|(x, y)| {
                let attrs = |d: &Document| d.tag.as_ref().map(|t| t.attrs.clone());
                x.key == y.key && x.id == y.id && x.title == y.title && attrs(x) == attrs(y)
            }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::{Access, Workspace};

    fn copy() -> tempfile::TempDir {
        fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                let t = to.join(e.file_name());
                if e.file_type().unwrap().is_dir() {
                    copy_dir(&e.path(), &t);
                } else {
                    std::fs::copy(e.path(), t).unwrap();
                }
            }
        }
        let d = tempfile::tempdir().unwrap();
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
        copy_dir(&src, d.path());
        d
    }

    /// <tyr-item id="0c8e64a2-77a5-4a4f-8f0e-6a4b1d2f9c31" type="unittest">
    /// Two snapshots compare by item id and hash: a changed item, a new one and (backwards)
    /// a removed one are found with their files, and an unchanged project gives an empty delta.
    /// <tyr-link type="verifies" target="fb4b210e-2db5-4611-82eb-26cd6873abc1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn delta_between_snapshots() {
        let d = copy();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let before = ws.snapshot().clone();
        ws.refresh().unwrap();
        assert!(Delta::between(&before, ws.snapshot()).is_empty());

        let first = ws.project().items[0].clone();
        crate::api::set::run_one(
            &mut ws,
            &crate::api::set::SetOne {
                item: first.id.clone(),
                replace: Some(first.title.clone()),
                with: Some(format!("{} again", first.title)),
                ..Default::default()
            },
        )
        .unwrap();
        let made = crate::api::ops::find("create")
            .unwrap()
            .run(
                &mut ws,
                serde_json::json!({"type": first.item_type, "file": "requirements/software/new.md", "title": "A new one", "fields": {"key": "SW-BRK-#", "asil": "QM"}}),
            )
            .unwrap()
            .to_json();
        let new_id = made["items"][0]["id"]
            .as_str()
            .or(made["id"].as_str())
            .unwrap()
            .to_string();
        ws.refresh().unwrap();
        let delta = Delta::between(&before, ws.snapshot());
        assert_eq!(delta.changed, vec![first.id.clone()]);
        assert_eq!(delta.added, vec![new_id.clone()]);
        assert!(delta.removed.is_empty());
        assert!(delta.files.contains(&first.file));
        assert!(
            delta
                .files
                .contains(&"requirements/software/new.md".to_string())
        );
        let back = Delta::between(ws.snapshot(), &before);
        assert_eq!(back.removed, vec![new_id]);
    }

    /// <tyr-item id="e831f0b1-4585-4e76-81f5-cabb1c2ca5fa" type="unittest">
    /// An external project counts as read otherwise when an item, a document's field or its
    /// model changed, and when it goes and comes back; not for prose alone, nor when it is
    /// read again the same.
    /// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
    /// </tyr-item>
    #[test]
    fn externals_changed_by_what_they_say() {
        let d = tempfile::tempdir().unwrap();
        let (own, lib) = (d.path().join("own"), d.path().join("lib"));
        let write = |f: &std::path::Path, text: &str| {
            std::fs::create_dir_all(f.parent().unwrap()).unwrap();
            std::fs::write(f, text).unwrap();
        };
        let items = "items:\n  - {name: req, files: [markdown]}\n";
        write(
            &own.join("tyr-model.yaml"),
            &format!("id: x/own\n{items}externals:\n  - {{id: x/lib, path: ../lib}}\n"),
        );
        let model = format!("id: x/lib\n{items}");
        write(&lib.join("tyr-model.yaml"), &model);
        let doc = |domain: &str, title: &str, prose: &str| {
            let id = "0a1b2c3d-0000-4000-8000-000000000001";
            let text = format!(
                "# Lib\n\n<tyr-doc domain=\"{domain}\"/>\n\n{prose}\n\n\
                 <tyr-item id=\"{id}\" type=\"req\">\n\n## {title}\n\n</tyr-item>\n"
            );
            write(&lib.join("a.md"), &text);
        };
        doc("pump", "One", "Some prose.");
        let mut ws = Workspace::open(&own, Access::ReadOnly).unwrap();
        let mut changed = |what: &str| {
            let before = ws.snapshot().clone();
            ws.refresh().unwrap();
            let ids = externals_changed(&before, ws.snapshot());
            assert!(ids.is_empty() || ids == ["x/lib"], "{what}: {ids:?}");
            !ids.is_empty()
        };
        assert!(!changed("read again"));
        doc("pump", "One", "Other prose.");
        assert!(!changed("prose"));
        doc("valve", "One", "Other prose.");
        assert!(changed("a document's field"));
        doc("valve", "Two", "Other prose.");
        assert!(changed("an item"));
        write(&lib.join("tyr-model.yaml"), &format!("name: Lib\n{model}"));
        assert!(changed("the model"));
        let away = d.path().join("away");
        std::fs::rename(&lib, &away).unwrap();
        assert!(changed("gone"));
        assert!(!changed("still gone"));
        std::fs::rename(&away, &lib).unwrap();
        assert!(changed("back"));
    }

    /// <tyr-item id="f3dd3994-2a38-4082-9a44-3575f45cf3ee" type="unittest">
    /// A document's own change, a layout given in its `<tyr-doc>`, changes no item but
    /// counts by its file, so that a front end reads the document again.
    /// <tyr-link type="verifies" target="fb4b210e-2db5-4611-82eb-26cd6873abc1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn delta_names_a_changed_document() {
        let d = copy();
        let path = d.path().join("requirements/overview.md");
        let text = std::fs::read_to_string(&path).unwrap();
        let mut ws = Workspace::open(d.path(), Access::ReadWrite).unwrap();
        let before = ws.snapshot().clone();
        let tag = "\n```xml tyr\n<tyr-doc tyr-layout=\"sw-spec\"/>\n```\n";
        std::fs::write(&path, format!("{text}{tag}")).unwrap();
        ws.refresh().unwrap();
        let delta = Delta::between(&before, ws.snapshot());
        assert!(delta.added.is_empty() && delta.changed.is_empty() && delta.removed.is_empty());
        assert_eq!(delta.files, vec!["requirements/overview.md".to_string()]);
    }
}
