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

    /// What changes a fingerprint and what does not, as a table, with literal values.
    mod table {
        use super::super::*;
        use crate::scan::Project;

        /// Fingerprints pinned by value: a change of the algorithm fails here first, by name,
        /// rather than through every example's reviewed links. The failure prints the table
        /// as it is now, to paste here once the change is meant (and the examples' links are
        /// reviewed again).
        const PINNED: &[(&str, &str)] = &[
            ("base", "sha256:c35b2e7c739c049d"),
            ("base in a C++ comment", "sha256:c35b2e7c739c049d"),
            ("several values", "sha256:758cf787503e389e"),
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
        /// level, wrapping, spaces inside a line (also a no-break space), HTML comments, key,
        /// counted fields and their values (a blank one counting, as today), and its
        /// references' targets change it; trailing spaces, blank lines, indentation, CRLF, a
        /// byte-order mark, the tag style, comment markers, another file, attribute order or
        /// form, the order of several values, fields marked `suspect: false`, derived
        /// fields, a reference's text, its own links, obsolete and (today) the item's type
        /// do not. Three fingerprints are pinned by value.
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
                // Not part of the fingerprint today.
                ("the type", Same, vec![("a.md", info.into_bytes())]),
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
                // A blank value counts as a value today.
                (
                    "a blank counted field against none",
                    Differs,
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
