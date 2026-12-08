//! Reviewed links (ADR 0006): a link of a type with `review: true` records a fingerprint of
//! its target as reviewed (`reviewed="sha256:…"`), and is suspect when the target's
//! fingerprint has changed since.

use sha2::{Digest, Sha256};

use crate::model::Model;
use crate::scan::{Item, Link};

/// The prefix of a fingerprint as written.
pub const PREFIX: &str = "sha256:";
/// Hex digits written: 64 bits, short enough to read in a tag.
const WRITTEN: usize = 16;
/// The fewest hex digits accepted from a file.
const SHORTEST: usize = 8;

/// The full SHA-256 (hex) of what a reviewer saw of `it`: its cleaned text, then each field
/// in name order (`name=value` as JSON), except those its type marks `suspect: false`.
/// `model` is the model of `it`'s own project.
fn digest(model: &Model, it: &Item) -> String {
    let ty = model.item_type(&it.item_type);
    let mut h = Sha256::new();
    h.update(crate::refs::without_contents(&it.data).as_bytes());
    for t in &it.ref_targets {
        h.update(b"\0ref=");
        h.update(t.as_bytes());
    }
    for (name, value) in &it.fields {
        let counted = ty
            .and_then(|t| t.field(name))
            .is_none_or(|f| f.suspect && f.derive.is_none());
        if counted {
            h.update(b"\0");
            h.update(name.as_bytes());
            h.update(b"=");
            h.update(serde_json::to_string(value).unwrap_or_default().as_bytes());
        }
    }
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The fingerprint a link to `it` records when it is reviewed: `sha256:` and 16 hex digits.
pub fn fingerprint(model: &Model, it: &Item) -> String {
    format!("{PREFIX}{}", &digest(model, it)[..WRITTEN])
}

/// The fingerprint of item `r` of the world, by its own project's model.
pub fn fingerprint_in(w: &crate::graph::World, r: crate::graph::ItemRef) -> String {
    let m = w.member(r.project).expect("a ref to a loaded project");
    fingerprint(&m.project.model, w.item(r))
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
    )?
    .word()
}

/// Whether `value` is a fingerprint tyr can compare: `sha256:` and 8 to 64 lower-case hex
/// digits (a longer one, written by another tool, is compared by its first digits).
pub fn is_fingerprint(value: &str) -> bool {
    value.strip_prefix(PREFIX).is_some_and(|h| {
        (SHORTEST..=64).contains(&h.len())
            && h.bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    })
}

/// Whether `recorded`, a fingerprint a link records, is that of `it` (by its project's
/// `model`), compared as [`link_review`] compares them.
pub fn matches(model: &Model, recorded: &str, it: &Item) -> bool {
    recorded
        .strip_prefix(PREFIX)
        .filter(|_| is_fingerprint(recorded))
        .is_some_and(|hex| digest(model, it).starts_with(hex))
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
    let hex = recorded
        .strip_prefix(PREFIX)
        .filter(|_| is_fingerprint(recorded))?;
    Some(if digest(target_model, target).starts_with(hex) {
        LinkReview::Current
    } else {
        LinkReview::Suspect
    })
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
            is_fingerprint(&base) && base.len() == PREFIX.len() + 16,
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
        let full = format!("{PREFIX}{}", digest(&p.model, target));
        let link = |ty: &str, reviewed: Option<&str>| Link {
            link_type: ty.into(),
            target: target.id.clone(),
            project: None,
            reviewed: reviewed.map(String::from),
            text: None,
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
}
