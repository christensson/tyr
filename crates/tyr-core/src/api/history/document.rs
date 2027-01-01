//! What a change did to documents' own fields, those their `<tyr-doc>` tags write. A document
//! is no item of a version ([`Scanned::items`], ADR 0024): a change of its fields makes no
//! link suspect, and it is listed on purpose, as a row of type `tyr-doc`.

use std::collections::BTreeSet;

use super::*;
use crate::api::diff::{FieldDiff, ItemChange, Moved, doc_field_diffs, unchanged};
use crate::model::DOC_TYPE;
use crate::scan::Document;

/// Which derived fields of a document's items read a field of the document that changed (as
/// `list`, without the obsolete ones). One
/// cause, said with the document: an item's own lines are the same, so it is not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct Derived {
    pub fields: Vec<String>,
    /// The types of the items that have them.
    pub types: Vec<String>,
    /// How many items these are.
    pub items: usize,
}

impl Derived {
    /// `changes key of 2 items`.
    pub fn words(&self) -> String {
        let s = if self.items == 1 { "" } else { "s" };
        format!(
            "changes {} of {} item{s}",
            self.fields.join(", "),
            self.items
        )
    }
}

/// What a row on a document says beside it, in `log` and `impact`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, schemars::JsonSchema)]
pub struct DocumentChange {
    /// Of a document (type `tyr-doc`) only: the file it was in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Moved>,
    /// Its fields that changed: of a document, and in a report's `--since` of an item too.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldDiff>,
    /// Of a document only: the derived fields of its items that read a field that changed.
    /// These items are not listed for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub derived: Option<Derived>,
}

impl DocumentChange {
    /// What `d` says of a document; empty for an item, whose fields its diff shows.
    pub fn of(d: &ItemDiff) -> Self {
        if !is_document(&d.item) {
            return Self::default();
        }
        DocumentChange {
            moved: d.moved.clone(),
            fields: d.fields.clone(),
            derived: d.derived.clone(),
        }
    }

    /// The change in the words of every front end's row, the first two fields with their
    /// values: `state: draft → approved, domain: WIP → WX and 1 more (changes key of 2
    /// items)`. Empty for an item. `modified`: the document is in both versions.
    pub fn words(&self, modified: bool) -> String {
        const SHOWN: usize = 2;
        let mut parts: Vec<String> = (self.moved.iter())
            .map(|m| format!("moved from {}", m.from))
            .collect();
        parts.extend((self.fields.iter().take(SHOWN)).map(|f| field_words(f, modified)));
        let mut out = parts.join(", ");
        if self.fields.len() > SHOWN {
            out.push_str(&format!(" and {} more", self.fields.len() - SHOWN));
        }
        if let Some(d) = &self.derived {
            out.push_str(&format!(" ({})", d.words()));
        }
        out
    }
}

/// `state: draft → approved`, `tags: +a -b`; of a document only one version has, `state:
/// draft`. A long value is not said.
pub(in crate::api) fn field_words(f: &FieldDiff, modified: bool) -> String {
    let name = &f.name;
    let both = f.old.is_some() && f.new.is_some();
    let value = |v: &Option<String>| match v.as_deref().map(str::trim) {
        None | Some("") => "(none)".to_string(),
        Some(v) => v.to_string(),
    };
    let read = |v: &Option<String>| -> Vec<String> {
        let words = v.iter().flat_map(|v| v.split_whitespace());
        words.map(str::to_string).collect()
    };
    // Two values that read alike, as an empty one and none, are not told apart by writing them.
    if f.is_long() || (modified && read(&f.old) == read(&f.new)) {
        return match modified {
            true => format!("{name} changed"),
            false => name.clone(),
        };
    }
    if !modified {
        return format!(
            "{name}: {}",
            value(if f.new.is_some() { &f.new } else { &f.old })
        );
    }
    if both && !(f.added.is_empty() && f.removed.is_empty()) {
        let signed = |sign: char, l: &[String]| -> Vec<String> {
            l.iter().map(|v| format!("{sign}{v}")).collect()
        };
        let all = [signed('+', &f.added), signed('-', &f.removed)].concat();
        return format!("{name}: {}", all.join(" "));
    }
    format!("{name}: {} → {}", value(&f.old), value(&f.new))
}

/// A document's version: the path it is at, and the document itself (`None`: the file has no
/// tag of tyr's).
#[derive(Clone, Copy)]
struct Side<'a> {
    path: &'a str,
    file: &'a Scanned,
}

impl<'a> Side<'a> {
    fn doc(&self) -> Option<&'a Document> {
        self.file.doc.as_ref()
    }

    /// The id its tag gives.
    fn id(&self) -> Option<&'a str> {
        (self.doc().filter(|d| d.raw_id.is_some())).map(|d| d.id.as_str())
    }

    fn fields(&self) -> &'a [crate::scan::RawFieldValue] {
        self.doc().map_or(&[], |d| &d.raw_fields)
    }
}

/// Whether both versions give an id and these differ: another document.
fn other_id(a: &Side, b: &Side) -> bool {
    matches!((a.id(), b.id()), (Some(a), Some(b)) if a != b)
}

/// Each document with fields in either version, with its other version: the one at the same
/// path; else, of the files that went and those that came, the one with its id, the one that
/// holds more than half of its items, or, without items in either, the one with the same text.
fn pairs(vs: &Versions) -> Vec<(Option<Side<'_>>, Option<Side<'_>>)> {
    fn side<'a>(path: &'a str, file: &'a Option<Rc<Scanned>>) -> Option<Side<'a>> {
        file.as_deref().map(|file| Side { path, file })
    }
    let mut files: Vec<(&str, &FileVersions)> =
        vs.files.iter().map(|(p, f)| (p.as_str(), f)).collect();
    let has = |v: &Option<Rc<Scanned>>| {
        (v.as_ref().and_then(|s| s.doc.as_ref())).is_some_and(|d| !d.raw_fields.is_empty())
    };
    // Most changes are of files without: nothing to pair.
    if !files.iter().any(|(_, f)| has(&f.old) || has(&f.new)) {
        return Vec::new();
    }
    files.sort_by_key(|(p, _)| *p);
    let mut out = Vec::new();
    let (mut gone, mut come) = (Vec::new(), Vec::new());
    for (path, f) in files {
        match (side(path, &f.old), side(path, &f.new)) {
            (Some(a), Some(b)) if !other_id(&a, &b) => out.push((Some(a), Some(b))),
            (a, b) => {
                gone.extend(a);
                come.extend(b);
            }
        }
    }
    // The file each of `gone` went to, and which of `come` are taken.
    let mut to: Vec<Option<usize>> = vec![None; gone.len()];
    let mut taken = vec![false; come.len()];
    let mut join = |g: usize, c: usize| {
        if to[g].is_none() && !taken[c] && !other_id(&gone[g], &come[c]) {
            to[g] = Some(c);
            taken[c] = true;
        }
    };
    let mut ids: HashMap<&str, usize> = HashMap::new();
    let mut items: HashMap<&str, usize> = HashMap::new();
    let mut texts: HashMap<&str, usize> = HashMap::new();
    for (c, s) in come.iter().enumerate() {
        if let Some(id) = s.id() {
            ids.entry(id).or_insert(c);
        }
        for it in &s.file.items {
            items.entry(it.id.as_str()).or_insert(c);
        }
        if s.file.items.is_empty() && !s.fields().is_empty() {
            texts.entry(s.file.text.as_str()).or_insert(c);
        }
    }
    for (g, s) in gone.iter().enumerate() {
        if let Some(&c) = s.id().and_then(|id| ids.get(id)) {
            join(g, c);
        }
    }
    // Two files that went into one: the one that gave more of its items to it.
    let mut kept: Vec<(usize, usize, usize)> = Vec::new();
    for (g, s) in gone.iter().enumerate() {
        let mut there: HashMap<usize, usize> = HashMap::new();
        for it in &s.file.items {
            if let Some(&c) = items.get(it.id.as_str()) {
                *there.entry(c).or_default() += 1;
            }
        }
        let most = there.into_iter().find(|(_, n)| 2 * n > s.file.items.len());
        kept.extend(most.map(|(c, n)| (n, g, c)));
    }
    kept.sort_by_key(|&(n, g, _)| (std::cmp::Reverse(n), g));
    for (_, g, c) in kept {
        join(g, c);
    }
    for (g, s) in gone.iter().enumerate() {
        if s.file.items.is_empty()
            && !s.fields().is_empty()
            && let Some(&c) = texts.get(s.file.text.as_str())
        {
            join(g, c);
        }
    }
    out.extend((gone.iter().zip(&to)).map(|(&g, c)| (Some(g), c.map(|c| come[c]))));
    out.extend(
        (come.iter().zip(&taken)).filter_map(|(&c, taken)| (!taken).then_some((None, Some(c)))),
    );
    out.retain(|(a, b)| [a, b].into_iter().flatten().any(|s| !s.fields().is_empty()));
    out
}

/// The derived fields of `items` that read one of the document's fields `changed`, directly
/// or through another derived field, the document's or the item's own.
fn derived(model: &Model, changed: &[FieldDiff], items: &[Item]) -> Option<Derived> {
    /// `read` with the derived fields of `def` that read something in it (`of_doc`: or
    /// anything of the document that `of_doc` has).
    fn follow<'m>(
        def: &'m crate::model::ItemType,
        mut read: BTreeSet<&'m str>,
        of_doc: Option<&BTreeSet<&str>>,
    ) -> BTreeSet<&'m str> {
        loop {
            let before = read.len();
            for f in &def.fields {
                let reads = |dep: &String| match (of_doc, dep.strip_prefix("doc.")) {
                    (Some(doc), Some(name)) => doc.contains(name),
                    // The whole document, its fields with it.
                    (Some(_), None) if dep == "doc" => true,
                    _ => read.contains(dep.as_str()),
                };
                if (f.derive.as_ref()).is_some_and(|d| d.deps.iter().any(reads)) {
                    read.insert(&f.name);
                }
            }
            if read.len() == before {
                return read;
            }
        }
    }
    let of_doc = (model.documents.fields.iter().map(|f| f.name.as_str()))
        .filter(|n| changed.iter().any(|c| c.name == *n))
        .collect();
    let of_doc = follow(&model.documents, of_doc, None);
    if of_doc.is_empty() {
        return None;
    }
    let mut fields = BTreeSet::new();
    let (mut types, mut count) = (Vec::new(), 0);
    for def in &model.items {
        let own = follow(def, BTreeSet::new(), Some(&of_doc));
        let n = match own.is_empty() {
            true => 0,
            false => (items.iter())
                .filter(|it| it.item_type == def.name && !it.obsolete)
                .count(),
        };
        if n > 0 {
            fields.extend(own);
            types.push(def.name.clone());
            count += n;
        }
    }
    (count > 0).then(|| Derived {
        fields: fields.into_iter().map(str::to_string).collect(),
        types,
        items: count,
    })
}

/// The documents whose own fields, or whose file, changed between the two versions, by path;
/// `pid`: of this external project. A document without fields is not among them.
pub(in crate::api) fn diffs(
    model: &Model,
    pid: Option<&str>,
    vs: &Versions,
    sel: &Selection,
) -> Vec<ItemDiff> {
    // A model that gives documents no fields has none to show, whatever a tag writes.
    if !sel.wants(Part::Fields) || model.documents.fields.is_empty() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (old, new) in pairs(vs) {
        let fields = [old, new].map(|s| s.map_or(&[][..], |s| s.fields()));
        let changed = doc_field_diffs(&model.documents, fields[0], fields[1], sel);
        let moved = match (&old, &new) {
            (Some(a), Some(b)) if a.path != b.path => Some(Moved {
                from: a.path.to_string(),
                to: b.path.to_string(),
            }),
            _ => None,
        };
        if changed.is_empty() && moved.is_none() {
            continue;
        }
        let Some(shown) = new.or(old) else { continue };
        let mut item = match shown.doc().or(old.and_then(|s| s.doc())) {
            Some(d) => crate::api::list::summary_of(d, pid),
            None => continue,
        };
        // Its last tag is gone, and the file with it was not read as a document.
        if shown.doc().is_none() {
            (item.line, item.end_line) = (1, 1);
            item.file = shown.path.to_string();
            if item.short_id.is_empty() {
                item.id = item.file.clone();
            }
            item.key = Some(item.file.clone());
        }
        let mut d = unchanged(item);
        d.change = match (&old, &new) {
            (None, _) => ItemChange::Added,
            (_, None) => ItemChange::Removed,
            _ => ItemChange::Modified,
        };
        if let (Some(_), Some(b)) = (&old, &new) {
            d.derived = derived(model, &changed, &b.file.items);
        }
        d.fields = changed;
        d.moved = moved;
        out.push(d);
    }
    out.sort_by(|a, b| a.item.file.cmp(&b.item.file));
    out
}

/// [`diffs`] as `impact` and `log` list them.
pub(super) fn changed(model: &Model, pid: Option<&str>, vs: &Versions) -> Vec<ChangedItem> {
    let all = Selection {
        only: &[],
        fields: &[],
    };
    (diffs(model, pid, vs, &all).into_iter())
        .map(|d| ChangedItem {
            change: match d.change {
                ItemChange::Added => Change::Added,
                ItemChange::Removed => Change::Removed,
                _ => Change::Modified,
            },
            parts: match d.change {
                ItemChange::Modified => crate::api::diff::parts(&d),
                _ => Vec::new(),
            },
            document: DocumentChange::of(&d),
            item: d.item,
            affects: false,
            prose: None,
            review: None,
            became: None,
            other_fields: false,
        })
        .collect()
}

/// What names the changed document `item` in `diff`, never an item whose key reads like a
/// path: the id its tag gives, which alone tells two documents that were at one path apart,
/// else `./PATH`; with its project (`PROJECT:./PATH`) for another one's.
pub fn document_name(item: &ItemSummary) -> String {
    let name = match item.short_id.is_empty() {
        true => format!("./{}", item.file),
        false => item.id.clone(),
    };
    match &item.project {
        Some(p) => format!("{p}:{name}"),
        None => name,
    }
}

/// Whether `item` is a document, not an item of a version.
pub(in crate::api) fn is_document(item: &ItemSummary) -> bool {
    item.item_type == DOC_TYPE
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Access;
    use crate::api::diff::{DiffArgs, diff};
    use crate::vcs::testing::{git, has_git};
    use std::path::Path;

    /// `key` reads the document's `domain` through its derived `code`, `mark` reads it
    /// through `key`; a `note` reads the document's `state`, a `test` nothing of it.
    const MODEL: &str = concat!(
        "vcs: git\n",
        "documents:\n",
        "  fields:\n",
        "    - {name: state, type: string}\n",
        "    - {name: domain, type: string}\n",
        "    - {name: owner, type: string}\n",
        "    - {name: about, type: string}\n",
        "    - {name: tags, type: string, multiple: true}\n",
        "    - {name: code, derive: 'D{domain}'}\n",
        "files:\n",
        "  - {name: markdown, tags: hidden}\n",
        "  - {name: python, extensions: [py], syntax: py}\n",
        "items:\n",
        "  - name: req\n",
        "    fields:\n",
        "      - {name: seq, type: string}\n",
        "      - {name: key, derive: '{doc.code}-{seq}', unique: true}\n",
        "      - {name: mark, derive: '<{key}>'}\n",
        "  - name: note\n",
        "    fields:\n",
        "      - {name: shown, derive: '{doc.state}'}\n",
        "  - name: test\n",
        "    fields:\n",
        "      - {name: key, type: string, unique: true}\n",
        "links:\n",
        "  - {name: verifies, from: test, to: req, review: true}\n",
    );

    const A: &str = "aaaaaaaa-0000-4000-8000-000000000001";
    const B: &str = "bbbbbbbb-0000-4000-8000-000000000001";

    fn id(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// Items `ns` of `ty`, their own lines the same wherever they stand.
    fn items(ty: &str, ns: std::ops::Range<usize>) -> String {
        ns.map(|n| {
            let id = id(n);
            format!("<tyr-item id=\"{id}\" type=\"{ty}\">\nText {n}.\n</tyr-item>\n\n")
        })
        .collect()
    }

    /// A document with the tag's attributes `tag`, then `rest`.
    fn doc(tag: &str, rest: &str) -> String {
        format!("# Doc\n\n<tyr-doc {tag}/>\n\n{rest}")
    }

    type Files = Vec<(&'static str, String)>;

    /// The files of `dir` are `files` and the model alone, committed.
    fn commit(dir: &Path, files: &Files) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            match p.is_dir() {
                true if p.ends_with(".git") => {}
                true => std::fs::remove_dir_all(p).unwrap(),
                false => std::fs::remove_file(p).unwrap(),
            }
        }
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
        for (path, text) in files {
            let p = dir.join(path);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, text).unwrap();
        }
        git(dir, &["add", "-A"]);
        git(dir, &["commit", "-q", "--allow-empty", "-m", "Commit"]);
    }

    fn row(change: &str, item: &ItemSummary, d: &DocumentChange) -> String {
        format!("{change} {} {}", item.file, d.words(change == "modified"))
    }

    fn listed(changed: &[ChangedItem]) -> Vec<String> {
        (changed.iter().filter(|c| c.is_document()))
            .map(|c| {
                assert!(!c.affects);
                let change = match c.change {
                    Change::Added => "added",
                    Change::Removed => "removed",
                    _ => "modified",
                };
                row(change, &c.item, &c.document)
            })
            .collect()
    }

    /// The documents that `diff`, `log` and `impact` list of the last commit: the same.
    fn documents(dir: &Path) -> Vec<String> {
        let ws = &Workspace::open(dir, Access::ReadOnly).unwrap();
        let base = || Some("HEAD~1".to_string());
        let args = DiffArgs {
            base: base(),
            head: Some("HEAD".to_string()),
            ..Default::default()
        };
        let of_diff: Vec<String> = (diff(ws, &args).unwrap().items.iter())
            .filter(|d| d.item.item_type == DOC_TYPE)
            .map(|d| {
                let change = match d.change {
                    ItemChange::Added => "added",
                    ItemChange::Removed => "removed",
                    _ => "modified",
                };
                row(change, &d.item, &DocumentChange::of(d))
            })
            .collect();
        let r = log(ws, &LogArgs::default()).unwrap();
        let first = git(dir, &["rev-parse", "HEAD"]);
        let of_log = (r.commits.iter().find(|c| c.commit.id == first.trim()))
            .map_or(Vec::new(), |c| listed(&c.changed));
        let args = ImpactArgs {
            base: base(),
            ..Default::default()
        };
        let mut of_impact = listed(&impact(ws, &args).unwrap().changed);
        let (mut diffed, mut logged) = (of_diff.clone(), of_log);
        for l in [&mut diffed, &mut logged, &mut of_impact] {
            l.sort();
        }
        assert_eq!(diffed, logged, "diff and log");
        assert_eq!(diffed, of_impact, "diff and impact");
        diffed
    }

    /// <tyr-item id="c0a7b9d2-51c4-4f3e-9a64-2f6d0b8e7c11" type="unittest">
    /// `diff`, `log` and `impact` list the same documents of a commit, each with the same
    /// words: one whose field changed, is new, gone or long, in Markdown, with CRLF and in a
    /// source file's comment; one that moved, known by its id, by more than half of its items
    /// (exactly half is not enough) or, without items, by its text; one added, removed, or
    /// split over two files; one whose id at the same path is another's. Not one without
    /// fields, one whose tag is written otherwise, gets an id or another layout, or whose
    /// list of values has another order. Each says which derived fields of its items read
    /// what changed, directly, through another field, in items of several types.
    /// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_whose_fields_changed() {
        if !has_git() {
            return;
        }
        let one = |path: &'static str, tag: &str, rest: &str| vec![(path, doc(tag, rest))];
        let reqs = |n: usize| items("req", 1..n + 1);
        let long = "a value of more than forty characters, so a long one";
        let py = |state: &str| format!("# <tyr-doc state=\"{state}\"/>\n\nx = 1\n");
        let (ida, idb) = (
            format!("id=\"{A}\" state=\"a\""),
            format!("id=\"{B}\" state=\"b\""),
        );
        let cases: Vec<(&str, Files, Files, Vec<&str>)> = vec![
            (
                "a value",
                one("r.md", "state=\"a\"", &items("test", 1..3)),
                one("r.md", "state=\"b\"", &items("test", 1..3)),
                vec!["modified r.md state: a → b"],
            ),
            (
                "without items",
                one("r.md", "state=\"a\"", ""),
                one("r.md", "state=\"b\"", ""),
                vec!["modified r.md state: a → b"],
            ),
            (
                "a field written and one taken away",
                one("r.md", "state=\"a\"", ""),
                one("r.md", "owner=\"ana\"", ""),
                vec!["modified r.md owner: (none) → ana, state: a → (none)"],
            ),
            (
                "three fields",
                one("r.md", "state=\"a\" owner=\"a\" about=\"a\"", ""),
                one("r.md", "state=\"b\" owner=\"b\" about=\"b\"", ""),
                vec!["modified r.md about: a → b, owner: a → b and 1 more"],
            ),
            (
                "a long value",
                one("r.md", "about=\"a\"", ""),
                one("r.md", &format!("about=\"{long}\""), ""),
                vec!["modified r.md about changed"],
            ),
            (
                "its first tag",
                vec![("r.md", "# Doc\n\nText.\n".into())],
                one("r.md", "state=\"a\"", ""),
                vec!["modified r.md state: (none) → a"],
            ),
            (
                "its last tag",
                one("r.md", "state=\"a\"", ""),
                vec![("r.md", "# Doc\n\nText.\n".into())],
                vec!["modified r.md state: a → (none)"],
            ),
            (
                "CRLF",
                vec![("r.md", doc("state=\"a\"", "").replace('\n', "\r\n"))],
                vec![("r.md", doc("state=\"b\"", "").replace('\n', "\r\n"))],
                vec!["modified r.md state: a → b"],
            ),
            (
                "a comment",
                vec![("m.py", py("a"))],
                vec![("m.py", py("b"))],
                vec!["modified m.py state: a → b"],
            ),
            (
                "derived, through two fields",
                one("r.md", "domain=\"A\"", &reqs(2)),
                one("r.md", "domain=\"B\"", &reqs(2)),
                vec!["modified r.md domain: A → B (changes key, mark of 2 items)"],
            ),
            (
                "derived, two types",
                one(
                    "r.md",
                    "domain=\"A\" state=\"a\"",
                    &(reqs(1) + &items("note", 5..6)),
                ),
                one(
                    "r.md",
                    "domain=\"B\" state=\"b\"",
                    &(reqs(1) + &items("note", 5..6)),
                ),
                vec![
                    "modified r.md domain: A → B, state: a → b (changes key, mark, shown of 2 items)",
                ],
            ),
            (
                "nothing reads it",
                one("r.md", "owner=\"a\" domain=\"A\"", &reqs(2)),
                one("r.md", "owner=\"b\" domain=\"A\"", &reqs(2)),
                vec!["modified r.md owner: a → b"],
            ),
            (
                "no fields",
                vec![("r.md", reqs(2))],
                vec![("r.md", reqs(3))],
                vec![],
            ),
            (
                "written otherwise, an id, a layout, a list's order",
                one("r.md", "state=\"a\" tags=\"x, y\"", &reqs(1)),
                one(
                    "r.md",
                    &format!("tags=\"y, x\"  id=\"{A}\" state='a'"),
                    &reqs(1),
                ),
                vec![],
            ),
            (
                "added",
                vec![],
                one("r.md", "state=\"a\" domain=\"A\"", &reqs(2)),
                vec!["added r.md domain: A, state: a"],
            ),
            (
                "removed",
                one("r.md", "state=\"a\"", &reqs(2)),
                vec![],
                vec!["removed r.md state: a"],
            ),
            (
                "moved with its id",
                one("r.md", &ida, ""),
                one("s/z.md", &format!("{ida} owner=\"a\""), "Other text.\n"),
                vec!["modified s/z.md moved from r.md, owner: (none) → a"],
            ),
            (
                "moved with its items",
                one("r.md", "domain=\"A\"", &reqs(3)),
                one("z.md", "domain=\"B\"", &reqs(2)),
                vec!["modified z.md moved from r.md, domain: A → B (changes key, mark of 2 items)"],
            ),
            (
                "moved, nothing else",
                one("r.md", "domain=\"A\"", &reqs(3)),
                one("z.md", "domain=\"A\"", &reqs(3)),
                vec!["modified z.md moved from r.md"],
            ),
            (
                "moved with its text",
                one("r.md", "state=\"a\"", "Text.\n"),
                one("z.md", "state=\"a\"", "Text.\n"),
                vec!["modified z.md moved from r.md"],
            ),
            (
                "half of its items",
                one("r.md", "state=\"a\"", &reqs(4)),
                one("z.md", "state=\"a\"", &reqs(2)),
                vec!["added z.md state: a", "removed r.md state: a"],
            ),
            (
                "split over two, one with more",
                one("r.md", "state=\"a\"", &reqs(5)),
                vec![
                    ("y.md", doc("state=\"a\"", &items("req", 1..3))),
                    ("z.md", doc("state=\"b\"", &items("req", 3..6))),
                ],
                vec![
                    "added y.md state: a",
                    "modified z.md moved from r.md, state: a → b",
                ],
            ),
            (
                "two into one",
                vec![
                    ("y.md", doc("state=\"a\"", &items("req", 1..3))),
                    ("z.md", doc("state=\"b\"", &items("req", 3..6))),
                ],
                one("r.md", "state=\"b\"", &reqs(5)),
                vec!["modified r.md moved from z.md", "removed y.md state: a"],
            ),
            (
                "another document at the path",
                one("r.md", &ida, &reqs(1)),
                one("r.md", &idb, &reqs(1)),
                vec!["added r.md state: b", "removed r.md state: a"],
            ),
            (
                "two that swapped names",
                vec![("r.md", doc(&ida, "")), ("z.md", doc(&idb, ""))],
                vec![("r.md", doc(&idb, "")), ("z.md", doc(&ida, ""))],
                vec![
                    "modified r.md moved from z.md",
                    "modified z.md moved from r.md",
                ],
            ),
        ];
        for (what, before, after, expected) in cases {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            git(dir, &["init", "-q"]);
            commit(dir, &before);
            commit(dir, &after);
            assert_eq!(documents(dir), expected, "{what}");
        }
    }

    /// <tyr-item id="d1b8cae3-62d5-4a4f-8b75-3a7e1c9f8d22" type="unittest">
    /// Limits on what is compared and where: `--field` takes a document's field, alone or
    /// beside an item's, `--only` fields has documents and links or text has none; a path
    /// lists a moved document by its old and its new name and no document elsewhere; a
    /// document is asked for by its path, also when nothing changed in it, and by its id; the
    /// log of an item in it does not name the document's commit. Where the model gives
    /// documents no fields none is listed, whatever a tag writes. A merge lists a document only
    /// for what the merge changed itself.
    /// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
    /// <tyr-link type="verifies" target="21aa8bf9-9dff-470c-9cf1-7958608f14f0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_asked_for() {
        if !has_git() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        git(dir, &["init", "-q", "-b", "main"]);
        let reqs = items("req", 1..3);
        let first = |state: &str| {
            doc(
                &format!("id=\"{A}\" state=\"{state}\" owner=\"ana\""),
                &reqs,
            )
        };
        commit(
            dir,
            &vec![
                ("a/r.md", first("a")),
                ("b.md", doc("state=\"a\"", "")),
                ("a/k.md", "# Kept\n".into()),
            ],
        );
        commit(
            dir,
            &vec![
                ("c/z.md", first("b")),
                ("b.md", doc("state=\"a\"", "")),
                ("a/k.md", "# Kept\n".into()),
            ],
        );
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let ask = |f: &dyn Fn(&mut DiffArgs)| -> Vec<String> {
            let mut args = DiffArgs {
                base: Some("HEAD~1".into()),
                ..Default::default()
            };
            f(&mut args);
            let r = diff(&ws, &args).unwrap();
            (r.items.iter().filter(|d| d.item.item_type == DOC_TYPE))
                .map(|d| {
                    let fields: Vec<&str> = d.fields.iter().map(|f| f.name.as_str()).collect();
                    format!("{:?} {} {}", d.change, d.item.file, fields.join(","))
                })
                .collect()
        };
        let moved = ["Modified c/z.md state"];
        assert_eq!(ask(&|a| a.fields = vec!["state".into()]), moved);
        assert_eq!(
            ask(&|a| a.fields = vec!["seq".into(), "state".into()]),
            moved
        );
        assert_eq!(ask(&|a| a.only = vec![Part::Fields]), moved);
        assert!(ask(&|a| a.only = vec![Part::Links, Part::Text]).is_empty());
        for path in ["a", "c", "c/z.md"] {
            assert_eq!(ask(&|a| a.paths = vec![path.into()]), moved, "{path}");
        }
        assert!(ask(&|a| a.paths = vec!["b.md".into()]).is_empty());
        for name in ["c/z.md", A] {
            assert_eq!(ask(&|a| a.item = Some(name.into())), moved, "{name}");
        }
        assert_eq!(ask(&|a| a.item = Some("b.md".into())), ["Unchanged b.md "]);
        let bad = DiffArgs {
            fields: vec!["stat".into()],
            ..Default::default()
        };
        assert!(diff(&ws, &bad).is_err());

        // The old place too, in `log` and `impact`.
        let args = LogArgs {
            paths: vec!["a".into()],
            ..Default::default()
        };
        let r = log(&ws, &args).unwrap();
        let there = ["modified c/z.md moved from a/r.md, state: a → b"];
        assert_eq!(listed(&r.commits[0].changed), there);

        let changed = |args: &LogArgs| -> Vec<Vec<String>> {
            let r = log(&ws, args).unwrap();
            r.commits.iter().map(|c| listed(&c.changed)).collect()
        };
        let by_field = LogArgs {
            fields: vec!["state".into()],
            ..Default::default()
        };
        let shown = changed(&by_field);
        assert_eq!(
            shown[0],
            ["modified c/z.md moved from a/r.md, state: a → b"]
        );
        let of_item = LogArgs {
            item: Some(id(1)),
            fields: vec!["seq".into()],
            ..Default::default()
        };
        assert!(changed(&of_item).concat().is_empty());

        let undeclared = "vcs: git\nitems: [{name: req, fields: [{name: seq, type: string}]}]\n";
        std::fs::write(dir.join("tyr-model.yaml"), undeclared).unwrap();
        assert!(documents(dir).is_empty());
        std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();

        // One branch approves the document, the other changes its owner: the merge itself
        // changes nothing of it.
        let write = |from: &str, to: &str| {
            let p = dir.join("c/z.md");
            let text = std::fs::read_to_string(&p).unwrap();
            assert!(text.contains(from));
            std::fs::write(p, text.replace(from, to)).unwrap();
        };
        git(dir, &["switch", "-q", "-c", "side"]);
        write("# Doc", "# Document");
        git(dir, &["commit", "-qam", "Side"]);
        git(dir, &["switch", "-q", "main"]);
        write("state=\"b\"", "state=\"c\"");
        git(dir, &["commit", "-qam", "Main"]);
        git(dir, &["merge", "-q", "--no-edit", "side"]);
        let subjects = |ws: &Workspace| -> Vec<(String, Vec<String>)> {
            let r = log(ws, &LogArgs::default()).unwrap();
            (r.commits.iter())
                .map(|c| (c.commit.summary.clone(), listed(&c.changed)))
                .filter(|(_, l)| !l.is_empty())
                .take(1)
                .collect()
        };
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let main = (
            "Main".to_string(),
            vec!["modified c/z.md state: b → c".to_string()],
        );
        assert_eq!(subjects(&ws), [main]);
        git(dir, &["reset", "-q", "--hard", "HEAD~1"]);
        git(dir, &["merge", "-q", "--no-commit", "side"]);
        write("state=\"c\"", "state=\"d\"");
        git(dir, &["commit", "-qam", "Merged"]);
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        assert_eq!(subjects(&ws)[0].0, "Merged");
        assert_eq!(subjects(&ws)[0].1, ["modified c/z.md state: c → d"]);
    }

    /// <tyr-item id="6a0e13a5-cf4f-4c61-8dc9-60a13f3b9d44" type="unittest">
    /// Documents that are easily taken for others: of two that stood at one path each is found
    /// by its id, whole or as printed, and the one there now by the path; one named as an
    /// item's key is found by `./PATH`; two with one id by mistake are listed once each, with
    /// their own values, also by the reports; and the items counted are those `list` shows,
    /// without the obsolete ones.
    /// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_are_not_taken_for_others() {
        if !has_git() {
            return;
        }
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        git(dir, &["init", "-q"]);
        let named = |path: &str| {
            format!(
                "<tyr-item id=\"{}\" type=\"test\" key=\"{path}\">\nT.\n</tyr-item>\n",
                id(9)
            )
        };
        let same_id = |state: &str| doc(&format!("id=\"{}\" state=\"{state}\"", id(77)), "");
        let old = "<tyr-item id=\"00000003-0000-4000-8000-000000000000\" type=\"req\"";
        let reqs = items("req", 1..4).replace(old, &format!("{old} obsolete=\"true\""));
        let files = |new: bool| {
            let of = |a: &'static str, b: &'static str| if new { b } else { a };
            let tag = format!("id=\"{}\" owner=\"{}\"", of(A, B), of("ana", "bo"));
            vec![
                ("r.md", doc(&tag, "")),
                ("k.md", doc(&format!("domain=\"{}\"", of("A", "B")), &reqs)),
                ("t.md", named("k.md")),
                ("x.md", same_id(of("x", "xx"))),
                ("y.md", same_id(of("y", "yy"))),
            ]
        };
        commit(dir, &files(false));
        commit(dir, &files(true));
        let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
        let ask = |name: &str| {
            let args = DiffArgs {
                item: Some(name.into()),
                base: Some("HEAD~1".into()),
                ..Default::default()
            };
            let r = diff(&ws, &args).unwrap();
            assert_eq!(r.items.len(), 1, "{name}");
            let d = &r.items[0];
            format!("{:?} {}", d.change, DocumentChange::of(d).words(true))
        };
        for name in [B, &B[..8], "r.md", "./r.md"] {
            assert!(ask(name).starts_with("Added"), "{name}: {}", ask(name));
        }
        for name in [A, &A[..8]] {
            assert!(ask(name).starts_with("Removed"), "{name}: {}", ask(name));
        }
        let key = "Modified domain: A → B (changes key, mark of 2 items)";
        assert_eq!(ask("./k.md"), key);
        assert_eq!(ask("k.md"), "Unchanged ", "the item");

        let args = LogArgs {
            fields: vec!["state".into()],
            patch: true,
            limit: Some(1),
            ..Default::default()
        };
        let r = log(&ws, &args).unwrap();
        let both = ["modified x.md state: x → xx", "modified y.md state: y → yy"];
        assert_eq!(listed(&r.commits[0].changed), both);
        assert_eq!(r.commits[0].diffs.len(), 2);
        let args = crate::api::report::ReportArgs {
            since: Some("HEAD~1".into()),
            ..Default::default()
        };
        let r = crate::api::report::report(&ws, &args).unwrap();
        let rows = serde_json::to_value(&r).unwrap()["since"]["changed"]["rows"].clone();
        let y = (rows.as_array().unwrap().iter()).find(|r| r["item"]["file"] == "y.md");
        assert_eq!(y.unwrap()["fields"][0]["new"], "yy", "{rows}");
    }

    /// <tyr-item id="e2c9dbf4-73e6-4b5a-9c86-4b8f2dafae33" type="unittest">
    /// For four times as many documents renamed and changed in a commit, each with items,
    /// `log`, `diff` and `impact` allocate less than six times as often (quadratic: sixteen
    /// times): each finds its other version without going through all the others.
    /// <tyr-link type="verifies" target="6f0602b6-98c2-4ee9-a76f-d3a6c8e4c1a1"></tyr-link>
    /// </tyr-item>
    #[test]
    fn documents_are_paired_in_linear_time() {
        if !has_git() {
            return;
        }
        let work = |n: usize| -> u64 {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path();
            git(dir, &["init", "-q"]);
            for v in 0..2 {
                let sub = dir.join(format!("v{v}"));
                let _ = std::fs::remove_dir_all(dir.join("v0"));
                std::fs::create_dir_all(&sub).unwrap();
                std::fs::write(dir.join("tyr-model.yaml"), MODEL).unwrap();
                for k in 0..n {
                    let text = doc(
                        &format!("state=\"{v}\""),
                        &items("req", 3 * k + 1..3 * k + 4),
                    );
                    std::fs::write(sub.join(format!("d{k}.md")), text).unwrap();
                }
                git(dir, &["add", "-A"]);
                git(dir, &["commit", "-qm", "Commit"]);
            }
            let (rows, allocations) = crate::alloc_count::allocations(|| documents(dir));
            assert_eq!(rows.len(), n);
            allocations
        };
        let (small, large) = (work(20), work(80));
        assert!(large < 6 * small, "{small}, {large}");
    }
}
