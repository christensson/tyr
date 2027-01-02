//! Reviewed links (ADR 0006): a link of a type with `review: true` records a fingerprint of
//! its target as reviewed (`reviewed="v2:sha256:…"`), and is suspect when the target's
//! fingerprint has changed since.
//!
//! Fingerprints carry the version of their calculation. The current one, `v2:`, counts the
//! target's item type; an older one, written without a version (`sha256:…`), did not. A
//! link still holding an older one is compared by that older calculation, and `tyr check
//! --fix` writes it in the current form where it still matches (ADR 0006).

pub mod same;

use sha2::{Digest, Sha256};

use crate::model::{ItemType, Model};
use crate::scan::{Item, Link};

/// The prefix of a fingerprint's digest as written.
pub const PREFIX: &str = "sha256:";
/// The version of the calculation the fingerprints tyr writes carry, before [`PREFIX`].
pub const VERSION: &str = "v2:";
/// Hex digits written: 64 bits, short enough to read in a tag.
const WRITTEN: usize = 16;
/// The fewest hex digits accepted from a file.
const SHORTEST: usize = 8;

/// The calculation a fingerprint was made with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Form {
    /// Without a version: the item type not counted.
    Old,
    /// `v2:`: the item type counted.
    Current,
}

/// The form and the hex digits of `recorded`, if it is a fingerprint tyr can compare.
fn parse(recorded: &str) -> Option<(Form, &str)> {
    let (form, rest) = match recorded.strip_prefix(VERSION) {
        Some(rest) => (Form::Current, rest),
        None => (Form::Old, recorded),
    };
    let hex = rest.strip_prefix(PREFIX)?;
    ((SHORTEST..=64).contains(&hex.len())
        && hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
    .then_some((form, hex))
}

/// Whether the field `name` of an item of type `ty` is part of a review: a change of it makes
/// the links to the item suspect. Not one the model marks `suspect: false`, nor a derived one.
pub fn counts(ty: Option<&ItemType>, name: &str) -> bool {
    ty.and_then(|t| t.field(name))
        .is_none_or(|f| f.suspect && f.derive.is_none())
}

/// The full SHA-256 (hex) of what a reviewer saw of `it`: its item type (in the current
/// form), its cleaned text, then each field in name order (`name=value` as JSON), except
/// those its type marks `suspect: false`. `model` is the model of `it`'s own project.
fn digest(model: &Model, it: &Item, form: Form) -> String {
    let ty = model.item_type(&it.item_type);
    let mut h = Sha256::new();
    if form == Form::Current {
        h.update(b"type=");
        h.update(it.item_type.as_bytes());
        h.update(b"\0");
    }
    h.update(crate::refs::without_contents(&it.data).as_bytes());
    for t in &it.ref_targets {
        h.update(b"\0ref=");
        h.update(t.as_bytes());
    }
    // The older form was made when a blank value still counted as a value: put the
    // blanks the scan now leaves out back, as they were read then (the first value of a
    // name, typed when it parses, else a string).
    let mut older;
    let fields = match form {
        Form::Current => &it.fields,
        Form::Old => {
            older = it.fields.clone();
            let mut seen = std::collections::HashSet::new();
            for f in &it.raw_fields {
                if seen.insert(f.name.as_str()) && f.value.trim().is_empty() {
                    let v = ty
                        .and_then(|d| d.field(&f.name))
                        .and_then(|d| d.parse(&f.value).ok())
                        .unwrap_or_else(|| serde_json::Value::String(f.value.clone()));
                    older.insert(f.name.clone(), v);
                }
            }
            &older
        }
    };
    for (name, value) in fields {
        if counts(ty, name) {
            h.update(b"\0");
            h.update(name.as_bytes());
            h.update(b"=");
            h.update(serde_json::to_string(value).unwrap_or_default().as_bytes());
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The fingerprint a link to `it` records when it is reviewed: `v2:sha256:` and 16 hex
/// digits.
pub fn fingerprint(model: &Model, it: &Item) -> String {
    format!(
        "{VERSION}{PREFIX}{}",
        &digest(model, it, Form::Current)[..WRITTEN]
    )
}

/// The fingerprint of `it` in the older form, for tests of links that still record one.
#[cfg(test)]
pub(crate) fn older_fingerprint(model: &Model, it: &Item) -> String {
    format!("{PREFIX}{}", &digest(model, it, Form::Old)[..WRITTEN])
}

/// The fingerprint of item `r` of the world, by its own project's model.
pub fn fingerprint_in(w: &crate::graph::World, r: crate::graph::ItemRef) -> String {
    let m = w.member(r.project).expect("a ref to a loaded project");
    fingerprint(&m.project.model, w.item(r))
}

/// Whether the item `a` reads otherwise than `b`, another version of it, each with its world: in
/// its text, its type or a field that a review is about. Not for its status, also where the
/// model has that reviewed: it says how far the same text is.
pub fn reads_otherwise(
    a: (&crate::graph::World, crate::graph::ItemRef),
    b: (&crate::graph::World, crate::graph::ItemRef),
) -> bool {
    if a.0.item(a.1).hash() == b.0.item(b.1).hash() {
        return false;
    }
    let said = |(w, r): (&crate::graph::World, crate::graph::ItemRef)| {
        let m = w.member(r.project).expect("a ref to a loaded project");
        let mut it = w.item(r).clone();
        it.fields.retain(|f, _| !f.eq_ignore_ascii_case("status"));
        fingerprint(&m.project.model, &it)
    };
    said(a) != said(b)
}

/// What whoever links an item read of it ([`Workspace::read_of`](crate::api::Workspace)).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Read<'a> {
    /// The item as it is: a command or an assistant's call reads and links in one go.
    AsItIs,
    /// The version with this hash ([`Item::hash`]): time passes in a form between the choice
    /// and the write.
    Hash(&'a str),
    /// A form that did not say.
    NotSaid,
}

/// Why a new link of a reviewed type gets no fingerprint.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unread {
    /// The target is obsolete, which is not reviewed (`check` warns `link-to-obsolete`).
    Obsolete,
    /// The target's file holds an unresolved merge conflict ([`in_conflict`]): it would be of a
    /// text with both sides in it.
    Conflict,
    /// The target is not what was read any more.
    Changed,
    NotSaid,
    /// A new item of the link has its template's title or text still: nobody read the pair.
    NoText,
}

impl Unread {
    /// Why the link waits for a review, where nothing else says it, for every front end:
    /// `linked refines SYS-2, to be reviewed: it changed since you chose it`.
    pub fn words(self) -> Option<&'static str> {
        match self {
            Unread::Obsolete | Unread::Conflict => None,
            Unread::Changed => Some("to be reviewed: it changed since you chose it"),
            Unread::NotSaid => {
                Some("to be reviewed: the form did not say which text of it you saw")
            }
            Unread::NoText => {
                Some("to be reviewed: the new item's title or text is still a placeholder")
            }
        }
    }
}

/// The fingerprint a new link of a reviewed type to `r` is written with, as whoever links an
/// item has reviewed it: of the text they `read`, or none.
pub fn fingerprint_for_link(
    w: &crate::graph::World,
    r: crate::graph::ItemRef,
    read: Read,
) -> Result<String, Unread> {
    if w.item(r).obsolete {
        return Err(Unread::Obsolete);
    }
    if in_conflict(w, r) {
        return Err(Unread::Conflict);
    }
    match read {
        Read::NotSaid => Err(Unread::NotSaid),
        Read::Hash(h) if h != w.item(r).hash() => Err(Unread::Changed),
        // The one of the project as it is read here, which the hash is compared with too.
        Read::Hash(_) | Read::AsItIs => Ok(fingerprint_in(w, r)),
    }
}

/// Whether the file of item `r` holds an unresolved merge conflict.
pub fn in_conflict(w: &crate::graph::World, r: crate::graph::ItemRef) -> bool {
    w.member(r.project).is_some_and(|m| {
        m.project
            .open_conflicts()
            .contains_key(w.item(r).file.as_str())
    })
}

/// Why a link of a reviewed type takes no part in review: its target is obsolete, or the
/// model does not allow it between these item types. `check` reports such a link on its
/// own (`link-to-obsolete`, `link-not-allowed`); it is retargeted or removed, not
/// reviewed, so neither `check` nor `review` asks for a review of it. `source` is an item
/// of `src`, `link` one of its links, `target` the item it points to.
pub fn not_reviewable(
    src: &crate::scan::Project,
    source: &Item,
    link: &Link,
    target: &Item,
) -> Option<&'static str> {
    if target.obsolete {
        return Some("its target is obsolete");
    }
    let model = &src.model;
    let local = crate::graph::is_local(src, link);
    if model.item_type(&source.item_type).is_none()
        || (local && model.item_type(&target.item_type).is_none())
    {
        return None; // an unknown item type, reported on its own
    }
    let to = match (&link.project, local) {
        (Some(p), false) => crate::model::qualified(p, &target.item_type),
        _ => target.item_type.clone(),
    };
    model
        .link_rule(&link.link_type, &source.item_type, &to)
        .is_none()
        .then_some("the model does not allow it")
}

/// The review word (`suspect`, `unreviewed`) of edge `e` of the world, seen from item
/// `from`; `None` for a current link, a link of a type that is not reviewed, a link from
/// an obsolete item (which `check` leaves alone too) and one [`not_reviewable`].
pub fn edge_word(
    w: &crate::graph::World,
    from: crate::graph::ItemRef,
    e: &crate::graph::WorldEdge,
) -> Option<&'static str> {
    edge_review(w, from, e)?.word()
}

/// Where the link of edge `e` stands, seen as [`edge_word`] sees it; `None` for a link that
/// is not reviewed.
pub fn edge_review(
    w: &crate::graph::World,
    from: crate::graph::ItemRef,
    e: &crate::graph::WorldEdge,
) -> Option<LinkReview> {
    let (src, dst) = if e.outgoing {
        (from, e.other)
    } else {
        (e.other, from)
    };
    let source = w.item(src);
    if source.obsolete {
        return None;
    }
    let sm = w.member(src.project)?;
    let dm = w.member(dst.project)?;
    if not_reviewable(sm.project, source, &source.links[e.link], w.item(dst)).is_some() {
        return None;
    }
    link_review(
        &sm.project.model,
        &source.links[e.link],
        w.item(dst),
        &dm.project.model,
    )
}

/// Whether `value` is a fingerprint tyr can compare: `v2:` (or nothing, in the older form),
/// `sha256:` and 8 to 64 lower-case hex digits (a longer one, written by another tool, is
/// compared by its first digits).
pub fn is_fingerprint(value: &str) -> bool {
    parse(value).is_some()
}

/// Whether `value` is a fingerprint of the older form, without a version.
pub fn is_old_form(value: &str) -> bool {
    parse(value).is_some_and(|(form, _)| form == Form::Old)
}

/// Whether `recorded`, a fingerprint a link records, is that of `it` (by its project's
/// `model`), by the calculation of its form, as [`link_review`] compares them.
pub fn matches(model: &Model, recorded: &str, it: &Item) -> bool {
    parse(recorded).is_some_and(|(form, hex)| digest(model, it, form).starts_with(hex))
}

/// Where a reviewed link stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkReview {
    /// Its fingerprint matches its target.
    Current,
    /// Its target changed since it was reviewed.
    Suspect,
    /// It has never been reviewed (no fingerprint).
    Unreviewed,
}

impl LinkReview {
    /// The word every view uses: `suspect`, `unreviewed`; `None` when current.
    pub fn word(self) -> Option<&'static str> {
        match self {
            LinkReview::Current => None,
            LinkReview::Suspect => Some("suspect"),
            LinkReview::Unreviewed => Some("unreviewed"),
        }
    }
}

/// Where `link` (written in an item of the project with model `model`) stands against
/// `target` (of the project with model `target_model`); `None` when its type is not
/// reviewed, or its fingerprint is not one tyr can compare (reported by the parser).
pub fn link_review(
    model: &Model,
    link: &Link,
    target: &Item,
    target_model: &Model,
) -> Option<LinkReview> {
    if !model.reviewed_type(&link.link_type) {
        return None;
    }
    let Some(recorded) = &link.reviewed else {
        return Some(LinkReview::Unreviewed);
    };
    parse(recorded)?;
    Some(if matches(target_model, recorded, target) {
        LinkReview::Current
    } else {
        LinkReview::Suspect
    })
}

/// The links of the opened project's items that `keep` accepts whose fingerprint is of the
/// older form and still matches its target: what `tyr check --fix` writes in the current
/// form, the review unchanged. Each as (item index, link index, the current fingerprint),
/// in item order. Links `check` leaves alone (from an obsolete item, not reviewable) are
/// left out.
pub fn upgrades(
    w: &crate::graph::World,
    keep: &dyn Fn(&Item) -> bool,
) -> Vec<(usize, usize, String)> {
    let own = w.own().project;
    let mut out = Vec::new();
    for (i, it) in own.items.iter().enumerate() {
        if it.obsolete || !keep(it) {
            continue;
        }
        let from = crate::graph::ItemRef::local(i);
        for e in w.edges(from).iter().filter(|e| e.outgoing) {
            let l = w.link(e);
            if !l.reviewed.as_deref().is_some_and(is_old_form)
                || !own.model.reviewed_type(&l.link_type)
            {
                continue;
            }
            let (target, Some(dm)) = (w.item(e.other), w.member(e.other.project)) else {
                continue;
            };
            if not_reviewable(own, it, l, target).is_some() {
                continue;
            }
            if link_review(&own.model, l, target, &dm.project.model) == Some(LinkReview::Current) {
                out.push((i, e.link, fingerprint_in(w, e.other)));
            }
        }
    }
    out
}

/// Whether version control holds `text` in place of a file's own (Git LFS), or text that is
/// not UTF-8 (an encrypted file): what the file said there is not known.
pub fn stands_for_a_file(text: &str) -> bool {
    text.starts_with("version https://git-lfs.github.com/") || text.contains('\u{fffd}')
}

/// `line` without its `reviewed="…"` attributes: what an item's line is apart from the
/// fingerprints `tyr review` writes.
pub fn without_reviewed(line: &str) -> std::borrow::Cow<'_, str> {
    static REVIEWED: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"\s+reviewed\s*=\s*("[^"]*"|'[^']*')"#).expect("valid regex")
    });
    REVIEWED.replace_all(line, "")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::scan::Project;

    const MODEL: &str = "items:\n  - name: req\n    fields:\n      - {name: key, type: string, unique: true}\n      - {name: status, type: {type: enum, values: [draft, done]}, suspect: false}\n      - {name: asil, type: string}\nlinks:\n  - name: refines\n    from: req\n    to: req\n    review: true\n  - name: relates\n";

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, Project) {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
        for (f, t) in files {
            std::fs::write(d.path().join(f), t).unwrap();
        }
        let p = Project::load(d.path()).unwrap();
        (d, p)
    }

    fn item(text: &str, attrs: &str) -> String {
        format!(
            "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\" key=\"R-1\"{attrs}>\n\n{text}\n\n</tyr-item>\n"
        )
    }

    fn print(files: &[(&str, &str)]) -> String {
        let (_d, p) = project(files);
        fingerprint(&p.model, &p.items[0])
    }

    /// <tyr-item id="41fc8bde-2dff-4ae0-b31a-7b9f4b997966" type="unittest">
    /// The fingerprint covers the target's cleaned text and its fields except those marked
    /// `suspect: false`: the same through reformatting (comment markers, indentation, plain
    /// or in a source comment), different after a change of text or of a counted field,
    /// the same after a change of status; another tool's longer fingerprint is compared by
    /// its first digits.
    /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
    /// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn fingerprints() {
        let base = print(&[("a.md", &item("The brake shall act.", " asil=\"D\""))]);
        assert!(
            is_fingerprint(&base) && base.len() == VERSION.len() + PREFIX.len() + 16,
            "{base}"
        );
        let src = "fn f() {}\n\n    // <tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\" key=\"R-1\" asil=\"D\">\n    //   The brake shall act.\n    // </tyr-item>\n";
        assert_eq!(print(&[("a.rs", src)]), base);
        assert_eq!(
            print(&[(
                "a.md",
                &item("The brake shall act.", " asil=\"D\" status=\"done\"")
            )]),
            base,
            "status is not counted"
        );
        assert_ne!(
            print(&[("a.md", &item("The brake shall stop.", " asil=\"D\""))]),
            base
        );
        assert_ne!(
            print(&[("a.md", &item("The brake shall act.", " asil=\"B\""))]),
            base
        );
        assert!(is_fingerprint("sha256:0123456789abcdef0123456789abcdef"));
        for bad in ["sha256:12", "sha256:XYZ12345", "md5:0123456789abcdef", ""] {
            assert!(!is_fingerprint(bad), "{bad}");
        }
    }

    /// <tyr-item id="dd47c73c-18b3-4dd1-9791-788b96f4d305" type="unittest">
    /// A link of a reviewed type is current when its fingerprint matches its target (also
    /// by a longer one's first digits), suspect when it does not, unreviewed without one;
    /// a link of another type, or with a value that is no fingerprint, has no state.
    /// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
    /// </tyr-item>
    #[test]
    fn link_states() {
        let (_d, p) = project(&[("a.md", &item("The brake shall act.", ""))]);
        let target = &p.items[0];
        let full = format!(
            "{VERSION}{PREFIX}{}",
            digest(&p.model, target, Form::Current)
        );
        let link = |ty: &str, reviewed: Option<&str>| Link {
            link_type: ty.into(),
            target: target.id.clone(),
            project: None,
            reviewed: reviewed.map(String::from),
            text: None,
            unknown: Vec::new(),
            nth: 0,
            line: 1,
            col: 1,
        };
        let state = |l: &Link| link_review(&p.model, l, target, &p.model);
        let now = fingerprint(&p.model, target);
        assert_eq!(
            state(&link("refines", Some(&now))),
            Some(LinkReview::Current)
        );
        assert_eq!(
            state(&link("refines", Some(&full))),
            Some(LinkReview::Current)
        );
        assert_eq!(
            state(&link("refines", Some("sha256:0000000000000000"))),
            Some(LinkReview::Suspect)
        );
        assert_eq!(state(&link("refines", None)), Some(LinkReview::Unreviewed));
        assert_eq!(state(&link("relates", None)), None);
        assert_eq!(
            state(&link("relates", Some("sha256:0000000000000000"))),
            None
        );
        assert_eq!(state(&link("refines", Some("nope"))), None);
        assert_eq!(LinkReview::Suspect.word(), Some("suspect"));
        assert_eq!(LinkReview::Current.word(), None);
        assert_eq!(p.model.reviewed_types(), ["refines"]);
    }

    /// What changes a fingerprint and what does not, as a table, with literal values.
    mod table {
        use super::super::*;
        use crate::scan::Project;

        /// Fingerprints pinned by value: a change of the algorithm fails here first, by name,
        /// rather than through every example's reviewed links. The failure prints the table
        /// as it is now, to paste here once the change is meant (and the examples' links are
        /// reviewed again).
        const PINNED: &[(&str, &str)] = &[
            ("base", "v2:sha256:360a97782fb0039d"),
            ("base in a C++ comment", "v2:sha256:360a97782fb0039d"),
            ("several values", "v2:sha256:12ad0f1ce1acb9fb"),
        ];

        const MODEL: &str = "items:
  - name: req
    fields: &fields
      - {name: key, type: string, unique: true}
      - {name: asil, type: string}
      - {name: status, type: string, suspect: false}
      - {name: market, type: {type: enum, values: [eu, uk, us]}, multiple: true}
      - {name: code, derive: 'C-{status}'}
  - name: info
    fields: *fields
links:
  - {name: refines, from: [req, info], to: [req, info], review: true}
";
        const ID: &str = "11111111-1111-4111-8111-111111111111";
        const R2: &str = "22222222-2222-4222-8222-222222222222";
        const R3: &str = "33333333-3333-4333-8333-333333333333";

        /// The text of the base item: a title, a paragraph with a reference, a list.
        const TEXT: &str = "### Pump stop

The pump shall stop within 2 s, as <tyr-ref target=\"22222222-2222-4222-8222-222222222222\">R-2</tyr-ref> asks.

- at a leak
- at a fault";

        /// The item in a Markdown file, its tags fenced.
        fn md(attrs: &str, text: &str) -> String {
            format!(
                "# Doc\n\n```xml tyr\n<tyr-item id=\"{ID}\" type=\"req\" key=\"R-1\"{attrs}>\n```\n\n{text}\n\n```xml tyr\n</tyr-item>\n```\n"
            )
        }

        /// The item in source comments: `open` before the first line, `mark` before each.
        fn comment(open: &str, mark: &str, close: &str, attrs: &str) -> String {
            let mut s =
                format!("int x;\n{open}<tyr-item id=\"{ID}\" type=\"req\" key=\"R-1\"{attrs}>\n");
            for l in TEXT.lines() {
                s += &format!("{}{l}\n", if l.is_empty() { mark.trim_end() } else { mark });
            }
            s + &format!("{mark}</tyr-item>{close}\n")
        }

        /// The fingerprint of item R-1 among `files`, with the items R-2 and R-3 beside it.
        fn print_with(model: &str, files: &[(&str, &[u8])]) -> String {
            let d = tempfile::tempdir().unwrap();
            std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
            let others = format!(
                "<tyr-item id=\"{R2}\" type=\"req\" key=\"R-2\">\nTwo.\n</tyr-item>\n\n<tyr-item id=\"{R3}\" type=\"req\" key=\"R-3\">\nThree.\n</tyr-item>\n"
            );
            std::fs::write(d.path().join("b.md"), others).unwrap();
            for (f, t) in files {
                let p = d.path().join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(p, t).unwrap();
            }
            let p = Project::load(d.path()).unwrap();
            let it = (p.items.iter().find(|i| i.id == ID))
                .unwrap_or_else(|| panic!("R-1 not read: {:?}", p.diagnostics));
            fingerprint(&p.model, it)
        }

        fn print(files: &[(&str, &[u8])]) -> String {
            print_with(MODEL, files)
        }

        fn base_with(attrs: &str, text: &str) -> Vec<u8> {
            md(&format!(" asil=\"B\"{attrs}"), text).into_bytes()
        }

        /// Files by name, with their bytes.
        type Files<'a> = Vec<(&'a str, Vec<u8>)>;

        #[derive(Debug, Clone, Copy, PartialEq)]
        enum Print {
            Same,
            Differs,
        }
        use Print::*;

        /// <tyr-item id="3dbd8794-9caa-4400-b720-ec305b357d47" type="unittest">
        /// A table of changes to a link's target, each marked as changing its fingerprint
        /// (the link turns suspect) or not: its words, title, letter case, list, heading
        /// level, wrapping, spaces inside a line (also a no-break space), a blank line where none
        /// was, the indentation of one line, HTML comments, key,
        /// counted fields (one the model does not have too) and their values (a blank one as
        /// none), and its references' targets change it; trailing spaces, more blank lines,
        /// those at the ends, the indentation all lines share, CRLF, a
        /// byte-order mark, the tag style, comment markers, another file, attribute order or
        /// form, the order of several values, fields marked `suspect: false`, derived
        /// fields, a reference's text, its own links, attributes tyr does not know and
        /// obsolete do not; the item's type
        /// does (the current form, `v2:`). Three fingerprints are pinned by value.
        /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
        /// <tyr-link type="verifies" target="3de47a3b-7f23-4153-80e3-4705e60047dc"></tyr-link>
        /// </tyr-item>
        #[test]
        fn fingerprint_table() {
            let base = print(&[("a.md", &base_with("", TEXT))]);
            let text = |from: &str, to: &str| {
                assert!(TEXT.contains(from), "{from}");
                base_with("", &TEXT.replacen(from, to, 1))
            };
            let crlf = String::from_utf8(base_with("", TEXT))
                .unwrap()
                .replace('\n', "\r\n");
            let bom = [b"\xef\xbb\xbf".as_slice(), &base_with("", TEXT)].concat();
            let plain = format!(
                "<tyr-item id=\"{ID}\" type=\"req\" key=\"R-1\" asil=\"B\">\n\n{TEXT}\n\n</tyr-item>\n"
            );
            let as_field = md(
                "",
                &format!("<tyr-field name=\"asil\">B</tyr-field>\n{TEXT}"),
            );
            let reordered = format!(
                "# Doc\n\n```xml tyr\n<tyr-item asil=\"B\" key=\"R-1\" type=\"req\" id=\"{ID}\">\n```\n\n{TEXT}\n\n```xml tyr\n</tyr-item>\n```\n"
            );
            let cpp = comment("// ", "// ", "", " asil=\"B\"");
            let block = comment("/* ", " * ", " */", " asil=\"B\"");
            let indented = comment("    // ", "    //   ", "", " asil=\"B\"");
            let python = comment("# ", "# ", "", " asil=\"B\"").replace("int x;", "x = 1");
            let linked = text(
                "- at a leak",
                &format!("<tyr-link type=\"refines\" target=\"{R2}\"/>\n- at a leak"),
            );
            let info = String::from_utf8(base_with("", TEXT))
                .unwrap()
                .replace("type=\"req\"", "type=\"info\"");
            let rows: Vec<(&str, Print, Files)> = vec![
                // The text as a reader sees it, and the fields that count.
                ("a word", Differs, vec![("a.md", text("2 s", "3 s"))]),
                (
                    "the title",
                    Differs,
                    vec![("a.md", text("Pump stop", "Pump halt"))],
                ),
                (
                    "letter case",
                    Differs,
                    vec![("a.md", text("The pump", "The Pump"))],
                ),
                (
                    "a list item removed",
                    Differs,
                    vec![("a.md", text("\n- at a fault", ""))],
                ),
                (
                    "- made *",
                    Differs,
                    vec![("a.md", text("- at a leak", "* at a leak"))],
                ),
                (
                    "the heading level",
                    Differs,
                    vec![("a.md", text("### Pump", "## Pump"))],
                ),
                (
                    "a paragraph wrapped again",
                    Differs,
                    vec![("a.md", text("stop within", "stop\nwithin"))],
                ),
                (
                    "two spaces inside a line",
                    Differs,
                    vec![("a.md", text("shall stop", "shall  stop"))],
                ),
                (
                    "an HTML comment added",
                    Differs,
                    vec![(
                        "a.md",
                        text("- at a fault", "- at a fault\n\n<!-- checked -->"),
                    )],
                ),
                (
                    "a no-break space",
                    Differs,
                    vec![("a.md", text("2 s", "2\u{a0}s"))],
                ),
                (
                    "the key renamed",
                    Differs,
                    vec![(
                        "a.md",
                        md(" asil=\"B\"", TEXT).replace("R-1", "R-9").into_bytes(),
                    )],
                ),
                (
                    "a counted field changed",
                    Differs,
                    vec![("a.md", md(" asil=\"C\"", TEXT).into_bytes())],
                ),
                (
                    "a counted field added",
                    Differs,
                    vec![("a.md", base_with(" market=\"eu\"", TEXT))],
                ),
                (
                    "a field the model does not have added",
                    Differs,
                    vec![("a.md", base_with(" colour=\"red\"", TEXT))],
                ),
                (
                    "a blank line where none was",
                    Differs,
                    vec![("a.md", text("\n- at a fault", "\n\n- at a fault"))],
                ),
                (
                    "one line indented",
                    Differs,
                    vec![("a.md", text("\n- at a fault", "\n  - at a fault"))],
                ),
                (
                    "a counted field removed",
                    Differs,
                    vec![("a.md", md("", TEXT).into_bytes())],
                ),
                (
                    "a counted field blank",
                    Differs,
                    vec![("a.md", md(" asil=\"\"", TEXT).into_bytes())],
                ),
                (
                    "a reference retargeted",
                    Differs,
                    vec![("a.md", text(R2, R3))],
                ),
                // Layout and where it is written.
                (
                    "trailing spaces",
                    Same,
                    vec![("a.md", text("Pump stop", "Pump stop  "))],
                ),
                (
                    "more blank lines",
                    Same,
                    vec![("a.md", text("\n\n- at", "\n\n\n\n- at"))],
                ),
                (
                    "attributes tyr does not know on a field and a link",
                    Same,
                    vec![(
                        "a.md",
                        md(
                            "",
                            &format!("<tyr-field name=\"asil\" x-by=\"tool\">B</tyr-field>\n{TEXT}\n<tyr-link type=\"refines\" target=\"{R2}\" x-seen=\"1\"/>"),
                        )
                        .into_bytes(),
                    )],
                ),
                (
                    "blank lines at the ends",
                    Same,
                    vec![("a.md", base_with("", &format!("\n\n{TEXT}\n\n")))],
                ),
                (
                    "indented, in a comment",
                    Same,
                    vec![("a.c", indented.clone().into_bytes())],
                ),
                ("CRLF", Same, vec![("a.md", crlf.into_bytes())]),
                ("a byte-order mark", Same, vec![("a.md", bom)]),
                ("plain tags", Same, vec![("a.md", plain.into_bytes())]),
                (
                    "in // comments",
                    Same,
                    vec![("a.cpp", cpp.clone().into_bytes())],
                ),
                (
                    "in a /* */ comment",
                    Same,
                    vec![("a.cpp", block.into_bytes())],
                ),
                ("in # comments", Same, vec![("a.py", python.into_bytes())]),
                (
                    "in another file",
                    Same,
                    vec![("sub/c.md", base_with("", TEXT))],
                ),
                (
                    "attributes in another order",
                    Same,
                    vec![("a.md", reordered.into_bytes())],
                ),
                (
                    "a field as <tyr-field>",
                    Same,
                    vec![("a.md", as_field.into_bytes())],
                ),
                // What a reviewer does not review.
                (
                    "a suspect: false field added, and its derived field",
                    Same,
                    vec![("a.md", base_with(" status=\"x\"", TEXT))],
                ),
                (
                    "the reference's text",
                    Same,
                    vec![("a.md", text("R-2</tyr-ref>", "[R-2](b.md)</tyr-ref>"))],
                ),
                ("the item's own links", Same, vec![("a.md", linked)]),
                (
                    "obsolete",
                    Same,
                    vec![("a.md", base_with(" obsolete=\"true\"", TEXT))],
                ),
                // The item type counts (the current form, `v2:`).
                ("the type", Differs, vec![("a.md", info.into_bytes())]),
            ];
            let mut wrong = Vec::new();
            for (name, want, files) in &rows {
                let files: Vec<(&str, &[u8])> =
                    files.iter().map(|(f, t)| (*f, t.as_slice())).collect();
                let have = if print(&files) == base { Same } else { Differs };
                if have != *want {
                    wrong.push(format!("{name}: {have:?}, the table says {want:?}"));
                }
            }
            // Pairs other than the base.
            let pairs = [
                (
                    "several values reordered",
                    Same,
                    base_with(" market=\"eu, uk\"", TEXT),
                    base_with(" market=\"uk, eu\"", TEXT),
                ),
                (
                    "a suspect: false field changed, its derived field too",
                    Same,
                    base_with(" status=\"x\"", TEXT),
                    base_with(" status=\"done\"", TEXT),
                ),
                // A blank value is no value.
                (
                    "a blank counted field against none",
                    Same,
                    md(" asil=\"\"", TEXT).into_bytes(),
                    md("", TEXT).into_bytes(),
                ),
            ];
            for (name, want, a, b) in &pairs {
                let (a, b) = (a.as_slice(), b.as_slice());
                let have = if print(&[("a.md", a)]) == print(&[("a.md", b)]) {
                    Same
                } else {
                    Differs
                };
                if have != *want {
                    wrong.push(format!("{name}: {have:?}, the table says {want:?}"));
                }
            }
            assert!(wrong.is_empty(), "{}", wrong.join("\n"));

            // The examples' fingerprints rest on these values.
            let several = print(&[("a.md", &base_with(" market=\"eu, uk\"", TEXT))]);
            let now = [
                ("base", base.clone()),
                ("base in a C++ comment", print(&[("a.cpp", cpp.as_bytes())])),
                ("several values", several),
            ];
            let table: String = (now.iter())
                .map(|(n, p)| format!("        (\"{n}\", \"{p}\"),\n"))
                .collect();
            let pinned: Vec<(String, String)> = (PINNED.iter())
                .map(|(n, p)| (n.to_string(), p.to_string()))
                .collect();
            let now: Vec<(String, String)> =
                now.into_iter().map(|(n, p)| (n.to_string(), p)).collect();
            assert_eq!(
                now, pinned,
                "the fingerprints changed; if that is meant, pin them:\n{table}"
            );
        }

        /// <tyr-item id="105d4d9a-9967-4a2b-8792-f05d3e7d4007" type="unittest">
        /// A fingerprint of the older form (`sha256:…`, no version) is compared by the
        /// older calculation, pinned by value: the base item's still matches and keeps its
        /// link current, though it is told apart as old; a changed word makes the link
        /// suspect; a changed type does not (the older form never counted it), and a blank
        /// value still counts there as it did. Fingerprints
        /// written now carry `v2:`, and one of the current form with an unknown version or
        /// none of the digits is no fingerprint.
        /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
        /// </tyr-item>
        #[test]
        fn older_fingerprints() {
            const OLD: &str = "sha256:c35b2e7c739c049d";
            let item = |text: &str, ty: &str| {
                let d = tempfile::tempdir().unwrap();
                std::fs::write(d.path().join("tyr-model.yaml"), MODEL).unwrap();
                let file = md("", text).replace(
                    "type=\"req\" key=\"R-1\"",
                    &format!("type=\"{ty}\" key=\"R-1\" asil=\"B\""),
                );
                std::fs::write(d.path().join("a.md"), file).unwrap();
                std::fs::write(
                    d.path().join("b.md"),
                    format!("<tyr-item id=\"{R2}\" type=\"req\" key=\"R-2\">\nTwo.\n</tyr-item>\n"),
                )
                .unwrap();
                let p = Project::load(d.path()).unwrap();
                let i = p.items.iter().position(|i| i.id == ID).unwrap();
                (p, i)
            };
            let (p, i) = item(TEXT, "req");
            let it = &p.items[i];
            assert!(is_old_form(OLD) && is_fingerprint(OLD));
            assert!(matches(&p.model, OLD, it), "the older calculation changed");
            let link = Link {
                link_type: "refines".into(),
                target: ID.into(),
                project: None,
                reviewed: Some(OLD.into()),
                text: None,
                unknown: Vec::new(),
                nth: 0,
                line: 1,
                col: 1,
            };
            let state = |p: &Project, i: usize| link_review(&p.model, &link, &p.items[i], &p.model);
            assert_eq!(state(&p, i), Some(LinkReview::Current));
            let now = fingerprint(&p.model, it);
            assert!(now.starts_with("v2:sha256:") && !is_old_form(&now), "{now}");
            let (p, i) = item(&TEXT.replacen("2 s", "3 s", 1), "req");
            assert_eq!(state(&p, i), Some(LinkReview::Suspect));
            let (p, i) = item(TEXT, "info");
            assert_eq!(
                state(&p, i),
                Some(LinkReview::Current),
                "the type did not count"
            );
            assert_ne!(fingerprint(&p.model, &p.items[i]), now, "it counts now");
            // A blank value counted when the older form was made: it still does there, and
            // is no value in the current form.
            let (p, i) = item(TEXT, "req\" note=\" ");
            assert_eq!(fingerprint(&p.model, &p.items[i]), now);
            assert_eq!(state(&p, i), Some(LinkReview::Suspect), "the blank counted");
            for bad in [
                "v3:sha256:c35b2e7c739c049d",
                "v2:c35b2e7c739c049d",
                "v2:sha256:",
            ] {
                assert!(!is_fingerprint(bad), "{bad}");
            }
        }

        /// <tyr-item id="89860430-c96b-4605-b4f4-a3af64f2e861" type="unittest">
        /// Across projects, the target's own model decides which of its fields count: a field
        /// it marks `suspect: false`, which the linking project's model does not know, changes
        /// nothing; a word of the text makes the link suspect.
        /// <tyr-link type="verifies" target="b01830d1-a2af-4fd3-b4f5-fc25fc4079eb"></tyr-link>
        /// </tyr-item>
        #[test]
        fn fingerprint_across_projects_by_the_targets_model() {
            let t = tempfile::tempdir().unwrap();
            let (up, down) = (t.path().join("up"), t.path().join("down"));
            std::fs::create_dir_all(&up).unwrap();
            std::fs::create_dir_all(&down).unwrap();
            std::fs::write(
            up.join("tyr-model.yaml"),
            "id: up\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: need\n    fields:\n      - {name: status, type: string, suspect: false}\n",
        )
        .unwrap();
            let need = |status: &str, text: &str| {
                let it = format!(
                    "<tyr-item id=\"{R2}\" type=\"need\" status=\"{status}\">\n{text}\n</tyr-item>\n"
                );
                std::fs::write(up.join("u.md"), it).unwrap();
            };
            need("draft", "Need.");
            let p = Project::load(&up).unwrap();
            let print = fingerprint(&p.model, &p.items[0]);
            std::fs::write(
            down.join("tyr-model.yaml"),
            "id: down\nexternals:\n  - {id: up, path: ../up}\nfiles:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\nlinks:\n  - {name: satisfies, from: req, to: 'up:need', review: true}\n",
        )
        .unwrap();
            std::fs::write(
            down.join("r.md"),
            format!("<tyr-item id=\"{ID}\" type=\"req\">\n<tyr-link type=\"satisfies\" target=\"{R2}\" project=\"up\" reviewed=\"{print}\"/>\nText.\n</tyr-item>\n"),
        )
        .unwrap();
            let codes = || {
                let ws = crate::api::Workspace::open(&down, crate::api::Access::ReadOnly).unwrap();
                let found = crate::check::check(&ws.snapshot().world());
                found.into_iter().map(|d| d.code).collect::<Vec<_>>()
            };
            assert_eq!(codes(), []);
            need("done", "Need.");
            assert_eq!(codes(), [], "a field the target's model does not count");
            need("done", "Needs.");
            assert_eq!(codes(), [crate::diagnostic::Code::SuspectLink]);
        }
    }
}
