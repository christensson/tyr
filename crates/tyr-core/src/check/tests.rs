//! The tests of `check.rs`.

use super::{blocks, forbidden_in, is_lower_of, sentence_start, sentences, starts_with, words};
use crate::api::{Access, Workspace};
use crate::diagnostic::Code;

/// <tyr-item id="6b0de0c4-41a7-4f5d-8a3e-9e2c5d7b1f77" type="unittest">
/// The wording rules find the same words, phrases and starts without copying each word of a
/// text in lower case as they did with it: in every document of the repository, and in
/// letters whose lower case is longer, depends on their place or has emphasis in it.
/// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
/// </tyr-item>
#[test]
fn wording_reads_words_as_copies_of_them() {
    fn copies(text: &str) -> Vec<String> {
        text.split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_lowercase)
            .collect()
    }
    fn starts(block: &str, prefix: &str) -> bool {
        let plain = |s: &str| -> String {
            s.chars()
                .filter(|c| !matches!(c, '*' | '_'))
                .flat_map(char::to_lowercase)
                .collect()
        };
        let p = plain(prefix);
        !p.is_empty() && plain(block).trim_start().starts_with(p.trim_start())
    }
    let entries: Vec<String> = [
        "shall",
        "İstanbul",
        "ΟΔΟΣ",
        "as appropriate",
        "e.g.",
        "the the",
        "Straße",
        "tyr",
        "Acceptance:",
        "**Accept",
        "* ",
        "--",
        "ACCEPTANCE",
        "x y z",
    ]
    .map(str::to_string)
    .to_vec();
    let mut texts: Vec<String> = [
        "",
        "The door SHALL. İSTANBUL ΟΔΟΣ οδος STRASSE straße",
        "**Acceptance**: seen",
        " _*Accept*ance:_ x",
        "the",
        "As  appropriate the The x-y z",
        "* a",
        "-- b",
    ]
    .map(str::to_string)
    .to_vec();
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for dir in ["docs", "docs/guide", "docs/adr", "reqs/sw"] {
        for f in std::fs::read_dir(top.join(dir)).unwrap() {
            let f = f.unwrap().path();
            if f.extension().is_some_and(|e| e == "md") {
                texts.push(std::fs::read_to_string(f).unwrap());
            }
        }
    }
    let mut found = 0;
    for text in &texts {
        let was = copies(text);
        let old: Vec<&str> = (entries.iter())
            .filter(|f| {
                let fw = copies(f);
                !fw.is_empty() && was.windows(fw.len()).any(|w| w == fw.as_slice())
            })
            .map(String::as_str)
            .collect();
        assert_eq!(forbidden_in(text, &entries), old);
        found += old.len();
        for e in &entries {
            let lower = e.to_lowercase();
            let now = words(text).any(|w| is_lower_of(&lower, w));
            assert_eq!(now, was.contains(&lower), "{e}");
            for b in blocks(text) {
                assert_eq!(
                    starts_with(&b.text, e),
                    starts(&b.text, e),
                    "{e}: {}",
                    b.text
                );
            }
            assert_eq!(starts_with(text, e), starts(text, e), "{e}");
        }
    }
    assert!(texts.len() > 60 && found > 60, "{} {found}", texts.len());
}

/// <tyr-item id="5e285b0b-27c7-441a-8f76-b4f4ecbdd4c5" type="unittest">
/// The wording helpers: phrases match whole words across punctuation and case, as the
/// model writes them; blocks are paragraphs and list items, with headings (setext too),
/// table rows and footnotes kept apart and code, HTML comments and a quote's `>` left
/// out; a block starts with a paragraph start whatever the emphasis; sentences end at
/// `.`, `!` or `?` before a space, not inside a number nor after an abbreviation.
/// <tyr-link type="verifies" target="693c78c2-335f-498c-b2c8-ce229464651c"></tyr-link>
/// </tyr-item>
#[test]
fn wording_helpers() {
    use super::{Block, BlockKind};
    let f = [
        "Easily".to_string(),
        "as appropriate".into(),
        "fast".into(),
        "e.g.".into(),
    ];
    assert_eq!(
        forbidden_in("Done EASILY, as\nappropriate; breakfast, e.g. this.", &f),
        ["Easily", "as appropriate", "e.g."]
    );
    let b = blocks(
        &crate::markdown::Words::of(concat!(
            "### Title\n\nThe pump shall run.\nIt shall stop.\n\n",
            "```\nshall\n```\n- **Acceptance:** one\n- two\n  more\n1. three\n\n",
            "| a | b |\n|---|---|\n\n<!-- it shall\nnot -->\n> Quoted text.\n\n",
            "    indented code\n\nSetext\n------\n\n[^n]: A note\n  that goes on.\n",
        ))
        .text,
    );
    let (p, l, o) = (BlockKind::Paragraph, BlockKind::ListItem, BlockKind::Other);
    let want = [
        (o, "### Title"),
        (p, "The pump shall run. It shall stop."),
        (l, "**Acceptance:** one"),
        (l, "two more"),
        (l, "three"),
        (o, "| a | b |"),
        (o, "|---|---|"),
        (p, "Quoted text."),
        (o, "Setext"),
        (o, "[^n]: A note that goes on."),
    ];
    let want: Vec<Block> = (want.iter())
        .map(|(kind, text)| Block {
            kind: *kind,
            text: text.to_string(),
        })
        .collect();
    assert_eq!(b, want);
    assert!(starts_with(&b[2].text, "acceptance:"));
    assert!(starts_with("**Acceptance**: x", "Acceptance:"));
    assert!(starts_with("Acceptance: x", "**Acceptance:**"));
    assert!(!starts_with(&b[1].text, "acceptance:"));
    assert_eq!(
        sentences("It shall take 1.5 s. Really? Yes! It logs, e.g. errors, i.e. all, cf. x. end"),
        [
            "It shall take 1.5 s.",
            "Really?",
            "Yes!",
            "It logs, e.g. errors, i.e. all, cf. x.",
            "end"
        ]
    );
    // Behind a number, a version or a file's name, and behind what closes around a sentence.
    for first in [
        "It shall hold below 0.5.",
        "It shall meet v1.2.",
        "It shall read a.yaml.",
        "**It shall close.**",
        "(It shall close now.)",
        "It shall show \"closed.\"",
        "It shall show “closed!”",
        "It shall close.[^1]",
        "**It shall close.**[^a][^b]",
        "It shall wait...",
    ] {
        for next in [
            "The pump shall stop.",
            "**The** pump shall stop.",
            "A pump shall stop.",
        ] {
            let text = format!("{first} {next}");
            assert_eq!(sentences(&text).last(), Some(&next), "{text}");
        }
    }
    // Not where the sentence goes on, nor after an abbreviation.
    for one in [
        "It shall meet 4.1. and shall log.",
        "It shall show \"Stop.\" and shall log.",
        "It shall run (at 0.5.) and shall log.",
        "It shall log, e.g. Errors, (i.e. All), at 5 p.m. UTC, z.B. Fehler, Ph.D. Work.",
        "It shall log (see fig. 3, etc.) and stop.",
        "It shall log a.b at 1.5 s and 0.5.",
        "It shall show \"Fault!\" (F-12) and shall log.",
        "It shall show \"Wait...\" 3 times and shall log.",
        "It shall show \"Ready?\" ASCII text and shall log.",
        "It shall use the (min.) T1 and shall log.",
        "Es soll „Halt!“ 3 mal zeigen und soll es loggen.",
        "It shall log.[^1 X",
    ] {
        assert_eq!(sentences(one), [one]);
    }
    assert_eq!(
        sentence_start("one two three four five six seven"),
        "one two three four five six…"
    );
}

/// <tyr-item id="b10affa8-790e-4677-b3d0-f9887c4641ef" type="unittest">
/// A `warn` coverage rule reports missing links as warnings with the usual code, its
/// coverage keeps the severity, a `true` rule still gives errors, and a value other than
/// true, false or warn is a model error.
/// <tyr-link type="verifies" target="a8fc3bda-3070-4e27-aadd-4c12ba1e0073"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_that_warns() {
    use crate::diagnostic::Severity;
    let d = tempfile::tempdir().unwrap();
    let model = |incoming: &str| {
        format!(
            "items:\n  - name: stk\n  - name: sys\nlinks:\n  - {{name: satisfies, from: sys, to: stk, require_incoming: {incoming}, require_outgoing: true}}\n"
        )
    };
    std::fs::write(d.path().join("tyr-model.yaml"), model("warn")).unwrap();
    std::fs::write(
        d.path().join("r.md"),
        "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"stk\">\nNeed.\n</tyr-item>\n\n<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"sys\">\nShall.\n</tyr-item>\n",
    )
    .unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let found: Vec<(Code, Severity)> = super::check(&ws.snapshot().world())
        .into_iter()
        .filter(|d| d.code != Code::TagStyle)
        .map(|d| (d.code, d.severity))
        .collect();
    assert_eq!(
        found,
        [
            (Code::MissingIncomingLink, Severity::Warning),
            (Code::MissingOutgoingLink, Severity::Error)
        ]
    );
    let cov = super::coverage(&ws.snapshot().world());
    assert_eq!(cov[0].severity, Severity::Warning);
    assert_eq!((cov[0].total, cov[0].missing.len()), (1, 1));

    std::fs::write(d.path().join("tyr-model.yaml"), model("true")).unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    assert!(
        super::check(&ws.snapshot().world())
            .iter()
            .filter(|d| d.code != Code::TagStyle)
            .all(|d| d.severity == Severity::Error)
    );
    std::fs::write(d.path().join("tyr-model.yaml"), model("maybe")).unwrap();
    let e = Workspace::open(d.path(), Access::ReadOnly).err().unwrap();
    assert!(e.message.contains("true, false or warn"), "{}", e.message);
}

/// <tyr-item id="c6f1d0a2-8e47-4b3c-9a15-2d7e6b0f4c81" type="unittest">
/// The later of two items with one id is reported as `duplicate-id` only: it is no
/// subject of an incoming or outgoing rule, so neither `check` nor coverage counts it as
/// missing a link, while its own links still cover the items they reach and items with
/// ids of their own are still reported.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// <tyr-link type="verifies" target="164b5713-a9c1-40d3-a3e1-5405c81ffa03"></tyr-link>
/// </tyr-item>
#[test]
fn duplicate_copy_is_no_subject() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: stk\n  - name: sys\n\
         links:\n  - {name: satisfies, from: sys, to: stk, require_incoming: true, \
         require_outgoing: true}\n",
    )
    .unwrap();
    let item = |n: u8, ty: &str, to: Option<u8>| {
        let link = to.map_or(String::new(), |t| {
            format!(
                "<tyr-link type=\"satisfies\" target=\"{t:08}-0000-4000-8000-000000000000\"/>\n"
            )
        });
        format!(
            "<tyr-item id=\"{n:08}-0000-4000-8000-000000000000\" type=\"{ty}\">\n{link}Text.\n</tyr-item>\n\n"
        )
    };
    let a = [
        item(1, "stk", None),
        item(3, "stk", None),
        item(4, "stk", None),
        item(2, "sys", Some(1)),
        item(5, "sys", None),
        item(6, "sys", Some(1)),
    ];
    // The copies: of a need, of a sys whose link covers stk 4, of a sys without links.
    let b = [
        item(1, "stk", None),
        item(2, "sys", Some(4)),
        item(6, "sys", None),
    ];
    std::fs::write(d.path().join("a.md"), a.concat()).unwrap();
    std::fs::write(d.path().join("b.md"), b.concat()).unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let found: Vec<(Code, String, usize)> = super::check(&ws.snapshot().world())
        .into_iter()
        .map(|d| (d.code, d.file, d.line))
        .collect();
    assert_eq!(
        found,
        [
            (Code::MissingIncomingLink, "a.md".to_string(), 5),
            (Code::MissingOutgoingLink, "a.md".to_string(), 18),
            (Code::DuplicateId, "b.md".to_string(), 1),
            (Code::DuplicateId, "b.md".to_string(), 5),
            (Code::DuplicateId, "b.md".to_string(), 10),
        ]
    );
    let cov = super::coverage(&ws.snapshot().world());
    assert_eq!(
        (cov[0].incoming, cov[0].total, cov[0].missing.len()),
        (true, 3, 1)
    );
    assert_eq!(
        (cov[1].incoming, cov[1].total, cov[1].missing.len()),
        (false, 3, 1)
    );
}

/// <tyr-item id="e260a80d-1f0d-4880-8c88-d477ed11df85" type="unittest">
/// Of an item without a type its links are checked, each that leads nowhere, stands twice
/// or is of an unknown type reported, but not what a type decides: its fields, its place, its
/// wording, and whether the model allows a link from it.
/// <tyr-link type="verifies" target="4501c9cd-14c4-4059-952f-e9c84516d537"></tyr-link>
/// </tyr-item>
#[test]
fn links_of_an_item_without_a_type_are_checked() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "files:\n  - {name: markdown, tags: hidden}\nitems:\n  - name: req\n    paths: ['reqs/**']\n    \
         required_words: [shall]\n    fields: [{name: owner, type: string, required: true}]\n  - name: test\n\
         links:\n  - {name: verifies, from: test, to: req}\n",
    )
    .unwrap();
    let id = |n: u8| format!("{n:08}-0000-4000-8000-000000000000");
    let link = |ty: &str, n: u8| format!("<tyr-link type=\"{ty}\" target=\"{}\"/>\n", id(n));
    std::fs::create_dir(d.path().join("reqs")).unwrap();
    let req = format!(
        "<tyr-item id=\"{}\" type=\"req\" owner=\"ann\">\nIt shall.\n</tyr-item>\n",
        id(1)
    );
    std::fs::write(d.path().join("reqs/r.md"), req).unwrap();
    let links = [
        link("verifies", 1),
        link("verifies", 1),
        link("verifies", 9),
        link("proves", 1),
    ];
    let bare = format!(
        "<tyr-item id=\"{}\" size=\"3\">\nNo type.\n{}</tyr-item>\n",
        id(2),
        links.concat()
    );
    std::fs::write(d.path().join("a.md"), bare).unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let mut all = super::check(&ws.snapshot().world());
    all.extend(super::strict(ws.project()));
    let found: Vec<(Code, usize)> = all.into_iter().map(|d| (d.code, d.line)).collect();
    assert_eq!(
        found,
        [
            (Code::MissingType, 1),
            (Code::DuplicateLink, 4),
            (Code::DanglingLink, 5),
            (Code::UnknownLinkType, 6),
        ]
    );
}

/// <tyr-item id="3e8b1c47-5a2d-4f69-9b0e-7c4d2a1f8e63" type="unittest">
/// A requirement counts a link of its name under any rule of that name, and a link of
/// any name in its `any_of`; the diagnostic names every counted link, the model reads
/// back as written, and an `any_of` name that is not a link name is a model error.
/// <tyr-link type="verifies" target="7dc3a6e7-06c1-4b49-922e-e8ce8e556cbc"></tyr-link>
/// </tyr-item>
#[test]
fn coverage_by_link_name_with_alternatives() {
    use crate::diagnostic::Severity;
    let d = tempfile::tempdir().unwrap();
    let model = |any_of: &str| {
        format!(
            "items:\n  - name: stk\n  - name: sys\n  - name: note\n  - name: reg\nlinks:\n  \
             - {{name: satisfies, from: sys, to: stk, require_incoming: true}}\n  \
             - {{name: satisfies, from: note, to: stk}}\n  \
             - {{name: complies_with, from: sys, to: reg, require_outgoing: {{any_of: [{any_of}], severity: warn}}}}\n"
        )
    };
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        model("satisfies, complies_with"),
    )
    .unwrap();
    let item = |id: &str, ty: &str, link: Option<(&str, &str)>| {
        let link = link
            .map(|(t, to)| format!("<tyr-link type=\"{t}\" target=\"{to}\"/>\n"))
            .unwrap_or_default();
        format!("<tyr-item id=\"{id}\" type=\"{ty}\">\nText.\n{link}</tyr-item>\n\n")
    };
    let (stk1, stk2, stk3) = (
        "11111111-1111-4111-8111-111111111111",
        "12111111-1111-4111-8111-111111111111",
        "13111111-1111-4111-8111-111111111111",
    );
    let reg = "21111111-1111-4111-8111-111111111111";
    let text = [
        item(stk1, "stk", None),
        item(stk2, "stk", None),
        item(stk3, "stk", None),
        item(reg, "reg", None),
        // Covers stk1 under the other `satisfies` rule.
        item(
            "31111111-1111-4111-8111-111111111111",
            "note",
            Some(("satisfies", stk1)),
        ),
        // Meets `complies_with`'s requirement by `satisfies`, and covers stk2.
        item(
            "41111111-1111-4111-8111-111111111111",
            "sys",
            Some(("satisfies", stk2)),
        ),
        item(
            "42111111-1111-4111-8111-111111111111",
            "sys",
            Some(("complies_with", reg)),
        ),
        item("43111111-1111-4111-8111-111111111111", "sys", None),
    ]
    .concat();
    std::fs::write(d.path().join("r.md"), text).unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let found: Vec<(Code, Severity, String, String)> = super::check(&ws.snapshot().world())
        .into_iter()
        .filter(|d| d.code != Code::TagStyle)
        .map(|d| {
            // These items have no key: name them by the id of the item at the line.
            let id = ws
                .project()
                .items
                .iter()
                .find(|it| it.line == d.line)
                .map(|it| it.short_id().to_string())
                .unwrap_or_default();
            (d.code, d.severity, id, d.message)
        })
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert_eq!(
        (found[0].0, found[0].1, found[0].2.as_str()),
        (Code::MissingIncomingLink, Severity::Error, &stk3[..8])
    );
    assert_eq!(
        (found[1].0, found[1].1, found[1].2.as_str()),
        (Code::MissingOutgoingLink, Severity::Warning, "43111111")
    );
    assert!(
        found[1].3.contains("'complies_with' or 'satisfies'"),
        "{}",
        found[1].3
    );
    let json = ws.project().model.to_json();
    assert_eq!(
        json["links"][2]["require_outgoing"],
        serde_json::json!({"any_of": ["complies_with", "satisfies"], "severity": "warn"})
    );

    std::fs::write(d.path().join("tyr-model.yaml"), model("traces")).unwrap();
    let e = Workspace::open(d.path(), Access::ReadOnly).err().unwrap();
    assert!(e.message.contains("any_of names 'traces'"), "{}", e.message);
}

/// <tyr-item id="537554dc-d9d5-41c6-b2c1-ce7682530734" type="unittest">
/// With `tags: fenced`, code-span and mixed items get `tag-style`, and so does a plain
/// `<tyr-doc>` (not one in a blockquote); text in an `xml tyr` block that is not a tag
/// gets `text-in-tag-block`; fenced items and a fenced `<tyr-doc>` get neither.
/// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
/// <tyr-link type="verifies" target="67d96271-b176-4936-8a8c-e4d06e01fb5c"></tyr-link>
/// </tyr-item>
#[test]
fn tag_style_and_text_in_tag_block() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let text = r#"`<tyr-item id="11111111-1111-4111-8111-111111111111" type="req">`

Spans.

`</tyr-item>`

```xml tyr
<tyr-item id="22222222-2222-4222-8222-222222222222" type="req">
```

Mixed.

</tyr-item>

```xml tyr
<tyr-item id="33333333-3333-4333-8333-333333333333" type="req">
```

Fenced.

```xml tyr
  note: this is not a tag
</tyr-item>
```
"#;
    std::fs::write(d.path().join("r.md"), text).unwrap();
    // A document's tag: plain is flagged, fenced is not, and one in a blockquote (no
    // fences there) is left alone.
    std::fs::write(d.path().join("d.md"), "# D\n\n<tyr-doc/>\n").unwrap();
    std::fs::write(d.path().join("f.md"), "```xml tyr\n<tyr-doc/>\n```\n").unwrap();
    std::fs::write(d.path().join("q.md"), "> <tyr-doc/>\n").unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let mut found: Vec<(String, Code, usize, usize)> = super::check(&ws.snapshot().world())
        .into_iter()
        .map(|d| (d.file, d.code, d.line, d.col))
        .collect();
    found.sort_by_key(|f| (f.0.clone(), f.2));
    let at = |f: &str, c, l, k| (f.to_string(), c, l, k);
    assert_eq!(
        found,
        [
            at("d.md", Code::TagStyle, 3, 1),
            at("r.md", Code::TagStyle, 1, 2),
            at("r.md", Code::TagStyle, 8, 1),
            at("r.md", Code::TextInTagBlock, 22, 3),
        ],
        "{found:?}"
    );
}

/// <tyr-item id="1272096c-54e1-4dcf-8e4f-701ea0d6e7cc" type="unittest">
/// `long-tag` for an opening tag past `line_width`, not for one within it, not for one
/// with only id and type, and not without the setting; a hand-wrapped tag in the wrong
/// style still gets `tag-style`.
/// <tyr-link type="verifies" target="88b5b780-e7e1-4b82-87aa-5d69ef1bee14"></tyr-link>
/// <tyr-link type="verifies" target="eaecbcee-e22d-431b-8830-4f63abd2814f"></tyr-link>
/// </tyr-item>
#[test]
fn long_tags() {
    let d = tempfile::tempdir().unwrap();
    let text = r#"<tyr-item id="11111111-1111-4111-8111-111111111111" type="req" note="a fairly long note">

Long.

</tyr-item>

<tyr-item id="22222222-2222-4222-8222-222222222222" type="req" note="short">

Short.

</tyr-item>

<tyr-item id="33333333-3333-4333-8333-333333333333" type="req-with-a-very-long-type-name">

Bare.

</tyr-item>

<tyr-item id="44444444-4444-4444-8444-444444444444" type="req"
  note="wrapped by hand">

Wrapped.

</tyr-item>
"#;
    std::fs::write(d.path().join("r.md"), text).unwrap();
    let codes = |model: &str| -> Vec<(Code, usize)> {
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        super::check(&ws.snapshot().world())
            .into_iter()
            .filter(|d| d.code != Code::UnknownItemType && d.code != Code::UnknownField)
            .map(|d| (d.code, d.line))
            .collect()
    };
    let items = "items:\n  - name: req\n    fields: [{name: note, type: string}]\n";
    assert_eq!(
        codes(&format!(
            "files:\n  - {{name: markdown, line_width: 80}}\n{items}"
        )),
        [
            (Code::LongTag, 1),
            (Code::TagStyle, 1),
            (Code::TagStyle, 7),
            (Code::TagStyle, 13),
            (Code::TagStyle, 19)
        ]
    );
    assert_eq!(
        codes(&format!(
            "files:\n  - {{name: markdown, tags: hidden}}\n{items}"
        )),
        []
    );
}

/// <tyr-item id="0e73a992-6041-4319-ad13-daba7cafc0ae" type="unittest">
/// A key two items share names neither: each is named by its short id, a unique key
/// stays the name, and a duplicate ending in a number gets the next free value.
/// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
/// <tyr-link type="verifies" target="758dc8c9-0259-4352-8f5f-27d3e95f270f"></tyr-link>
/// </tyr-item>
#[test]
fn shared_keys_are_named_by_short_id() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        "items:\n  - name: r\n    fields:\n      - {name: key, type: string, unique: true}\n",
    )
    .unwrap();
    let item = |id: &str, key: &str| {
        format!(
            "<tyr-item id=\"{id}\" type=\"r\">\n<tyr-field name=\"key\">{key}</tyr-field>\nText.\n</tyr-item>\n\n"
        )
    };
    std::fs::write(
        d.path().join("r.md"),
        item("11111111-1111-4111-8111-111111111111", "R-7")
            + &item("22222222-2222-4222-8222-222222222222", "R-7")
            + &item("33333333-3333-4333-8333-333333333333", "R-2"),
    )
    .unwrap();
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    let (p, g) = (ws.project(), ws.graph());
    let names: Vec<String> = (p.items.iter())
        .map(|it| crate::graph::unique_name(p, g, it))
        .collect();
    assert_eq!(names, ["11111111", "22222222", "R-2"]);
    assert_eq!(
        super::another_value(Some(p), "key", "R-7", "22222222"),
        "the next free is R-8 (`tyr set 22222222 --field key=R-8`)"
    );
    assert_eq!(
        super::another_value(Some(p), "key", "R-x", "22222222"),
        "give one of them another value (`tyr set 22222222 --field key=VALUE`)"
    );
}
