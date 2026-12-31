//! The tests of `md.rs`.

use super::*;

struct Keys;
impl Resolve for Keys {
    fn item(&self, t: &str) -> Option<(String, String)> {
        (t == "SW-1" || t.starts_with("8b8e")).then(|| ("SW-1".into(), "Latency".into()))
    }
}

/// FNV-1a: a hash that stays the same from one Rust to the next.
fn fnv(s: &str) -> u64 {
    s.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The repository's Markdown: the README, the user guide, the examples and its
/// requirements, by path.
fn corpus() -> Vec<(String, String)> {
    use std::path::{Path, PathBuf};
    fn walk(d: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(d) else {
            return;
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|e| e == "md") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = vec![root.join("README.md")];
    walk(&root.join("docs/guide"), &mut files);
    walk(&root.join("examples"), &mut files);
    walk(&root.join("reqs"), &mut files);
    (files.into_iter())
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let name = p
                .strip_prefix(&root)
                .ok()?
                .to_string_lossy()
                .replace('\\', "/");
            Some((name, text))
        })
        .collect()
}

/// Names every key-like target, so that the corpus takes the in-app links' paths too.
struct AnyKey;
impl Resolve for AnyKey {
    fn item(&self, t: &str) -> Option<(String, String)> {
        (t.contains('-') && t.chars().any(|c| c.is_ascii_digit()))
            .then(|| (t.to_string(), format!("Title of {t}")))
    }
    fn reads(&self) -> Option<&str> {
        Some("id")
    }
}

/// <tyr-item id="367ebb34-3b25-49c3-a6b9-385513d81d00" type="unittest">
/// The HTML rendered from the repository's Markdown (README, the user guide, examples,
/// requirements) stays as it was when `md.golden` was written (`TYR_BLESS=1` writes it
/// again); a file changed since is not compared.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn render_stays_as_it_was() {
    let golden = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/md.golden");
    let now: Vec<(String, u64, u64)> = corpus()
        .into_iter()
        .map(|(name, text)| {
            let html = render(&text, &(), false) + "\0" + &render(&text, &AnyKey, true);
            let (i, o) = (fnv(&text), fnv(&html));
            (name, i, o)
        })
        .collect();
    if std::env::var_os("TYR_BLESS").is_some() {
        let lines: Vec<String> = (now.iter())
            .map(|(n, i, o)| format!("{i:016x} {o:016x} {n}"))
            .collect();
        std::fs::write(&golden, lines.join("\n") + "\n").unwrap();
        return;
    }
    let kept = std::fs::read_to_string(&golden).unwrap();
    let mut compared = 0;
    for l in kept.lines() {
        let mut parts = l.splitn(3, ' ');
        let (i, o, n) = (parts.next(), parts.next(), parts.next());
        let Some((_, _, out)) = now.iter().find(|(name, input, _)| {
            Some(name.as_str()) == n && Some(format!("{input:016x}").as_str()) == i
        }) else {
            continue;
        };
        assert_eq!(Some(format!("{out:016x}").as_str()), o, "{l}");
        compared += 1;
    }
    assert!(
        compared > 0,
        "no file left as it was: TYR_BLESS=1 writes md.golden again"
    );
}

/// <tyr-item id="251b815c-b664-4c4e-ac0a-c8c8ebdb857e" type="unittest">
/// A text renders into leaves as the HTML has them: each with its kind, its HTML,
/// what holds it (list items, quotes, alerts, tyr blocks) and on a list item's first
/// block its marker, numbered on from the list's first number; a code block gives a
/// leaf per line and a table one per row.
/// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
/// </tyr-item>
#[test]
fn leaves_hold_what_render_draws() {
    let l = leaves(
        "# T\n\n3. a\n4. b\n   - [x] c\n\n> [!NOTE]\n> q\n\n```rs\nx\ny\n```\n\n| a |\n|---|\n| 1 |\n",
        &(),
    );
    let got: Vec<(Kind, &str, Vec<Holder>, Option<Bullet>)> = (l.iter())
        .map(|l| (l.kind.clone(), l.html.as_str(), l.holders.clone(), l.marker))
        .collect();
    use Holder::*;
    assert_eq!(
        got,
        [
            (Kind::Heading(1), "T", vec![], None),
            (Kind::Para, "a", vec![Item], Some(Bullet::Number(3))),
            (Kind::Para, "b", vec![Item], Some(Bullet::Number(4))),
            (
                Kind::Para,
                "<span class=\"task done\">☑</span> c",
                vec![Item, Item],
                Some(Bullet::Bullet)
            ),
            (
                Kind::Label("alert-title"),
                "Note",
                vec![Alert("note".into())],
                None
            ),
            (Kind::Para, "q", vec![Alert("note".into())], None),
            (Kind::Code("rs".into()), "x", vec![], None),
            (Kind::Code("rs".into()), "y", vec![], None),
            (Kind::Row, "<th>a</th>", vec![], None),
            (Kind::Row, "<td>1</td>", vec![], None),
        ]
    );
}

/// <tyr-item id="8d2f5b14-6e3a-4c97-b0d8-1a7e9c4f2b63" type="unittest">
/// An image is a chip naming it, its address in the title and never an `<img>` (a web
/// address a link that opens in a new tab); a document's front matter is shown as
/// written, apart from the text rendered after it.
/// <tyr-link type="verifies" target="e72c5cf6-4170-4602-a52a-011b97346c04"></tyr-link>
/// </tyr-item>
#[test]
fn images_named_front_matter_as_written() {
    let html = render(
        "See ![a \"plan\"](img/plan.png) and ![](https://x.org/a.png), ![p](x_(1).png).",
        &(),
        false,
    );
    assert!(!html.contains("<img"), "{html}");
    assert!(
        html.contains(
            "<span class=\"img\" title=\"img/plan.png\">image: a &quot;plan&quot;</span>"
        ),
        "{html}"
    );
    assert!(
        html.contains("<a class=\"img\" href=\"https://x.org/a.png\""),
        "{html}"
    );
    assert!(html.contains(">image</a>"), "{html}");
    assert!(
        html.contains("<span class=\"img\" title=\"x_(1).png\">image: p</span>."),
        "{html}"
    );
    assert!(!html.contains('!'), "{html}");
    let (front, rest) = front_matter("---\ntitle: <X>\n---\n\n# Notes\n").unwrap();
    assert_eq!(
        front,
        "<pre class=\"front\">---\ntitle: &lt;X&gt;\n---</pre>"
    );
    assert_eq!(rest, "\n# Notes\n");
    assert!(front_matter("# Notes\n\n---\n").is_none());
}

/// Knows two images: one there, one missing.
struct Images;
impl Resolve for Images {
    fn item(&self, _: &str) -> Option<(String, String)> {
        None
    }
    fn image(&self, url: &str) -> Option<Image> {
        match url {
            "a.png" => Some(Image::Shown {
                src: "/x/a.png?v=1&\"".into(),
                width: 640.0,
                height: 250.0,
                opens: true,
            }),
            "no.png" => Some(Image::Not("image not found: no.png".into())),
            _ => None,
        }
    }
}

/// <tyr-item id="c709c032-b5ed-4320-936e-23f731b478c7" type="unittest">
/// An image that is known stands in the text with its size, its description as its name and
/// tip, and opens in a new tab (in a link, the link leads); one that is missing says so with
/// its description. A heading, a table, a list and a text in the editor keep the label, and
/// one of another website is a label that leads there, never loaded.
/// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
/// </tyr-item>
#[test]
fn images_stand_where_they_are_written() {
    let show = |t: &str| render(t, &Images, false);
    assert_eq!(
        show("See ![A \"b\"](a.png) here."),
        "<p>See <a class=\"picture\" href=\"/x/a.png?v=1&amp;&quot;\" title=\"A &quot;b&quot;\" target=\"_blank\" rel=\"noreferrer\"><img src=\"/x/a.png?v=1&amp;&quot;\" alt=\"A &quot;b&quot;\" data-address=\"a.png\" loading=\"lazy\" decoding=\"async\" style=\"--width:640px;--ratio:2.56000\"></a> here.</p>"
    );
    assert!(show("> ![](a.png)").contains(" alt=\"a.png\""));
    assert_eq!(
        show("![A <b>](no.png)"),
        "<p><span class=\"img missing\" title=\"no.png\">image not found: no.png (A &lt;b&gt;)</span></p>"
    );
    let linked = show("[![A](a.png)](https://x.org/)");
    assert_eq!(linked.matches("<a ").count(), 1, "{linked}");
    assert!(linked.contains("<img src=\"/x/a.png"), "{linked}");
    for label in [
        "# ![A](a.png)",
        "| ![A](a.png) |\n|---|\n| ![A](a.png) |",
        "- ![A](a.png)",
        "1. x\n\n   ![A](a.png)",
        "![A](https://x.org/a.png)",
        "![A](//x.org/a.png)",
    ] {
        let html = show(label);
        assert!(
            !html.contains("<img") && html.contains(">image: A<"),
            "{html}"
        );
    }
    assert!(render("![A](a.png)", &(), false).contains(">image: A<"));
    assert_eq!(
        image_addresses("![a](x.png) `![b](y.png)` ![c][d] ![e](z_(1).png \"T\")"),
        ["x.png", "y.png", "z_(1).png"]
    );
}

/// <tyr-item id="5d7981f4-5113-4734-aea1-7161414e566c" type="unittest">
/// An image's box has its proportions before it is loaded, is at most as wide as the column
/// and the image and two thirds of the window high, and has the same light ground in the
/// dark theme.
/// <tyr-link type="verifies" target="80987331-ab46-4602-96ed-989f46d6b67d"></tyr-link>
/// </tyr-item>
#[test]
fn an_images_box_is_there_before_it() {
    let css = include_str!("../../static/tyr.css");
    let rule = &css[css.find("\n.md .picture img {").unwrap()..];
    let rule = &rule[..rule.find('}').unwrap()];
    for part in [
        "width: min(100%, var(--width), calc(66vh * var(--ratio)))",
        "aspect-ratio: var(--ratio)",
        "background: var(--picture)",
    ] {
        assert!(rule.contains(part), "{rule}");
    }
    assert_eq!(css.matches("--picture:").count(), 1, "one for both themes");
}

/// <tyr-item id="9e4d2b67-3c18-4f5a-a7d0-8b2e6f1c3a03" type="unittest">
/// Markdown is rendered with its blocks and inlines, a script in the text is
/// escaped, references and links starting with a key become in-app links (an unknown
/// target is marked), `<tyr-list>` is drawn as a framed block, and a quote in an
/// attribute cannot break out of the markup.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn escapes_and_renders() {
    let html = render(
        "### Title\n\nA <script>x</script> **bold** `a<b` and [SW-1: L](f.md#l).\n\n- one\n- two\n\n| a | b |\n|:--|--:|\n| 1 | 2 |\n\n> [!WARNING]\n> Careful.\n",
        &Keys,
        true,
    );
    assert!(!html.contains("<script>"), "{html}");
    assert!(html.contains("&lt;script&gt;"));
    assert!(!html.contains("Title"));
    assert!(html.contains("<strong>bold</strong>"));
    assert!(html.contains("<code>a&lt;b</code>"));
    assert!(html.contains("data-item=\"SW-1\""));
    assert!(html.contains("<ul><li>one</li><li>two</li></ul>"), "{html}");
    assert!(html.contains("text-align:right"));
    assert!(html.contains("alert-warning"));
    references_and_blocks();
    // Text that once crashed the renderer.
    render("x <tyr-ref</tyr-ref> y", &(), false);
    render("- a\n\u{3000}\u{3000}b", &(), false);
}

/// <tyr-item id="5cb81418-a39d-46ba-ac21-e7640eb76f23" type="unittest">
/// A quote that opens an alert is drawn as one of its kind, in any case, with the icon
/// of its kind, hidden from screen readers, before its label; a title after the kind
/// follows the label as rendered Markdown, its markup escaped, and never takes the
/// kind's place; a quote of another word in brackets stays a quote.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn alerts_by_kind_with_titles() {
    let titled = render(
        "> [!warning] Safety review\n> Needs:\n>\n> - one\n",
        &(),
        false,
    );
    assert!(
        titled.contains("<div class=\"alert alert-warning\">"),
        "{titled}"
    );
    assert!(
        titled.contains("</svg>Warning: Safety review</div>"),
        "{titled}"
    );
    assert!(titled.contains("<li>one</li>"), "{titled}");
    assert!(
        !titled.contains("[!") && !titled.contains("<blockquote>"),
        "{titled}"
    );
    let mut icons = std::collections::HashSet::new();
    for kind in tyr_core::markdown::ALERT_TYPES {
        let html = render(
            &format!("> [!{}]\n> Text.\n", kind.to_uppercase()),
            &(),
            false,
        );
        let class = format!("alert alert-{}\"", kind.to_lowercase());
        assert!(html.contains(&class), "{html}");
        assert!(html.contains(&format!("</svg>{kind}</div>")), "{html}");
        let svg = &html[html.find("<svg").unwrap()..html.find("</svg>").unwrap()];
        assert!(svg.contains("aria-hidden=\"true\""), "{html}");
        assert!(icons.insert(svg.to_string()), "{kind} has another's icon");
    }
    let html = render(
        "> [!note] <img src=x onerror=y> **a** `<b>`\n> T.\n",
        &(),
        false,
    );
    assert!(!html.contains("<img") && !html.contains("<b>"), "{html}");
    assert!(html.contains("Note: &lt;img"), "{html}");
    assert!(html.contains("<strong>a</strong>"), "{html}");
    let html = render("> [!TODO] Later\n> T.\n", &(), false);
    assert!(
        html.contains("<blockquote>") && !html.contains("alert"),
        "{html}"
    );
    // In a diff the leaf is the label's text alone, so that a changed title is a change.
    let l = leaves("> [!warning] Safety review\n> T.\n", &());
    assert_eq!(l[0].html, "Warning: Safety review");
    assert_eq!(l[0].holders, [Holder::Alert("warning".into())]);
}

fn references_and_blocks() {
    let html = render(
        "See <tyr-ref target=\"8b8e724f\" show=\"key\">SW-1</tyr-ref> and <tyr-ref target=\"nope\"/>.\n\n<tyr-list>\n\n- [SW-1: L](a.md)\n\n</tyr-list>\n",
        &Keys,
        false,
    );
    assert!(html.contains("class=\"ref\""), "{html}");
    assert!(html.contains("ref missing"), "{html}");
    // Another project's item is not missing: this project's items don't tell.
    let far = |t: &str| {
        let src = format!("<tyr-ref target=\"abcdef0123\" project=\"demo/lib\">{t}</tyr-ref>");
        render(&src, &(), false)
    };
    assert!(far("L-5").contains("<span class=\"ref\" title=\"in demo/lib\">L-5</span>"));
    assert!(far("").contains(">abcdef01</span>"));
    assert!(html.contains("tyr-block"), "{html}");
    // A table shows its rows, not the references that name them.
    let table = render(
        "<tyr-table columns=\"key\">\n<tyr-ref target=\"8b8e724f\"/>\n\n| Key |\n| --- |\n| SW-1 |\n\n</tyr-table>\n",
        &Keys,
        false,
    );
    assert!(table.contains("<table"), "{table}");
    assert!(!table.contains("class=\"ref"), "{table}");
    let attack = render(
        "<tyr-ref target='\" onmouseover=\"x'>a</tyr-ref>",
        &(),
        false,
    );
    assert!(!attack.contains("\" onmouseover"), "{attack}");
}

/// <tyr-item id="84d42f10-7dc3-44a9-bfac-8c4c34fc29cf" type="unittest">
/// Lists are read as CommonMark reads them: a change of bullet character or number
/// delimiter starts a new list (with or without a blank line between), a numbered list
/// keeps its first number, a numbered item starting at 1 ends a paragraph, and lists
/// nest in the item they are indented under, three deep, also under a tab; a line
/// indented four spaces or a tab does not end a paragraph.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn lists_start_where_the_marker_changes() {
    let md = |s: &str| render(s, &(), false);
    // A bullet, a blank line, then numbers with two spaces after the marker.
    let steps =
        "<ol><li>Step one: read the value.</li><li>Step two: compare the value.</li></ol>";
    let text = "- Check the value against the limit in these steps:\n\n1.  Step one: read the value.\n2.  Step two: compare the value.\n";
    assert_eq!(
        md(text),
        format!("<ul><li>Check the value against the limit in these steps:</li></ul>{steps}")
    );
    assert_eq!(md(&text.replace('\n', "\r\n")), md(text));
    // The same without the blank line.
    assert_eq!(
        md("- Check the value\n1. Step one\n2. Step two\n"),
        "<ul><li>Check the value</li></ul><ol><li>Step one</li><li>Step two</li></ol>"
    );
    // Numbers, then bullets.
    assert_eq!(
        md("1. Step one\n2. Step two\n\n- Check the value\n- Check the limit\n"),
        "<ol><li>Step one</li><li>Step two</li></ol><ul><li>Check the value</li><li>Check the limit</li></ul>"
    );
    // Another bullet character, another delimiter.
    assert_eq!(
        md("- Check the value\n- Check the limit\n\n* Other bullet\n"),
        "<ul><li>Check the value</li><li>Check the limit</li></ul><ul><li>Other bullet</li></ul>"
    );
    assert_eq!(
        md("1) Step one\n2) Step two\n\n3. Step three\n"),
        "<ol><li>Step one</li><li>Step two</li></ol><ol start=\"3\"><li>Step three</li></ol>"
    );
    // The first number is kept.
    assert_eq!(
        md("3. Step three\n4. Step four\n"),
        "<ol start=\"3\"><li>Step three</li><li>Step four</li></ol>"
    );
    // Numbers nested under a bullet's content (three spaces, or a tab), and bullets
    // under a number's.
    let nested = "<ul><li><p>Check the value</p><ol><li>Step one</li><li>Step two</li></ol></li><li>Check the limit</li></ul>";
    assert_eq!(
        md("- Check the value\n   1. Step one\n   2. Step two\n- Check the limit\n"),
        nested
    );
    assert_eq!(
        md("- Check the value\n\t1. Step one\n\t2. Step two\n- Check the limit\n"),
        nested
    );
    assert_eq!(
        md("1. Step one\n   - Check the value\n   - Check the limit\n2. Step two\n"),
        "<ol><li><p>Step one</p><ul><li>Check the value</li><li>Check the limit</li></ul></li><li>Step two</li></ol>"
    );
    // Three deep, then numbers.
    assert_eq!(
        md("- Level one\n  - Level two\n    - Level three\n      1. Step one\n"),
        "<ul><li><p>Level one</p><ul><li><p>Level two</p><ul><li><p>Level three</p><ol><li>Step one</li></ol></li></ul></li></ul></li></ul>"
    );
    // A numbered item ends a paragraph when it starts at 1; another number is text.
    assert_eq!(
        md("Check the value:\n1. Step one\n"),
        "<p>Check the value:</p><ol><li>Step one</li></ol>"
    );
    assert_eq!(
        md("Check the value in\n2026. Then stop.\n"),
        "<p>Check the value in 2026. Then stop.</p>"
    );
    assert_eq!(
        md("Check the value\n    1. Step one\n"),
        "<p>Check the value 1. Step one</p>"
    );
}

/// <tyr-item id="233fcb31-ccc0-465a-b5fd-f446b8a6193d" type="unittest">
/// Reading views render autolinks as links that open in a new tab with `noreferrer`,
/// their groups percent-encoded and nothing of the text able to break the markup;
/// plain text gets them too, escaped; [`render`], which the editors use, never adds one,
/// and the editors do not call the reading renderers.
/// <tyr-link type="verifies" target="b5711e78-3faa-474d-b910-83d2c96cb53d"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_only_where_text_is_read() {
    use tyr_core::autolink::{Autolinks, Spec, Which};
    let rules = Autolinks::compile(vec![Spec {
        name: "tracker".into(),
        pattern: r#"BUG-([\w"<>]+)"#.into(),
        url: "https://issues.example.com/browse/BUG-$1".into(),
        text: None,
    }])
    .unwrap();
    let no_key = |_: &str| false;
    let html = render_read(
        "See BUG-42.",
        &Keys,
        false,
        Some((&rules, Which::All)),
        &no_key,
    );
    assert_eq!(
        html,
        "<p>See <a href=\"https://issues.example.com/browse/BUG-42\" target=\"_blank\" rel=\"noreferrer\">BUG-42</a>.</p>"
    );
    let html = render_read(
        "BUG-a\"x< here",
        &Keys,
        false,
        Some((&rules, Which::All)),
        &no_key,
    );
    assert!(
        html.contains(concat!(
            "href=\"https://issues.example.com/browse/BUG-a%22x%3C\" target=\"_blank\" ",
            "rel=\"noreferrer\">BUG-a&quot;x&lt;</a>"
        )),
        "{html}"
    );
    // A label holding brackets (escaped by `apply`) is still one link.
    let bracketed = Autolinks::compile(vec![Spec {
        name: "tracker".into(),
        pattern: r"BUG-(\d+)".into(),
        url: "https://issues.example.com/browse/BUG-$1".into(),
        text: Some("[bug $1]".into()),
    }])
    .unwrap();
    let html = render_read(
        "See BUG-42.",
        &Keys,
        false,
        Some((&bracketed, Which::All)),
        &no_key,
    );
    assert!(html.contains("rel=\"noreferrer\">[bug 42]</a>."), "{html}");
    // A `text` field shows the rule's text too.
    let found = bracketed.find("See BUG-42.", Which::All, &no_key);
    assert!(
        plain_read("See BUG-42.", &found).contains("rel=\"noreferrer\">[bug 42]</a>."),
        "{found:?}"
    );
    // No rules, or the editors' renderer: the text as written.
    assert_eq!(
        render_read("See BUG-42.", &Keys, false, None, &no_key),
        "<p>See BUG-42.</p>"
    );
    assert_eq!(render("See BUG-42.", &Keys, false), "<p>See BUG-42.</p>");
    // A known key is the item's.
    let html = render_read("SW-1", &Keys, false, Some((&rules, Which::All)), &|k| {
        k == "SW-1"
    });
    assert!(!html.contains("issues.example.com"), "{html}");
    // Plain text.
    let text = "Seen in BUG-44 <script>";
    let found = rules.find(text, Which::All, &no_key);
    assert_eq!(
        plain_read(text, &found),
        "Seen in <a href=\"https://issues.example.com/browse/BUG-44\" target=\"_blank\" rel=\"noreferrer\">BUG-44</a> &lt;script&gt;"
    );
    // The editors render with the link-free renderer only.
    for src in [include_str!("../wysiwyg.rs"), include_str!("../build.rs")] {
        assert!(
            !src.contains("markdown_read")
                && !src.contains("render_read")
                && !src.contains("plain_read")
        );
    }
}

/// <tyr-item id="bc8e2d40-dda6-4daa-91f4-6eb6870dab1f" type="unittest">
/// The web UI's reading views leave as written what names an item, by the same rule as
/// the CLI and the TUI: a key or another unique field's value (read with the index), a
/// match inside a key, an id or a unique short id, and an external project's key and
/// short id; a longer match holding a key as a part is a link.
/// <tyr-link type="verifies" target="b5711e78-3faa-474d-b910-83d2c96cb53d"></tyr-link>
/// </tyr-item>
#[test]
fn autolinks_skip_names_of_items() {
    use crate::state::{Index, Names, Row, Selected, index_select, names_an_item};
    use tyr_core::autolink::{Autolinks, Spec, Which};
    let rule = |name: &str, pattern: &str, url: &str| Spec {
        name: name.into(),
        pattern: pattern.into(),
        url: url.into(),
        text: None,
    };
    let rules = Autolinks::compile(vec![
        rule("long", r"\d+-[A-Z]+-\d+", "https://wiki.example.com/id/$0"),
        rule("any", r"[A-Z]+-\d+", "https://issues.example.com/browse/$0"),
        rule("hash", r"\b[0-9a-f]{8}\b", "https://wiki.example.com/c/$0"),
    ])
    .unwrap();
    // The index reads the unique fields too, and keeps their values.
    let model = serde_json::json!({"items": [{"name": "r", "fields": [
        {"name": "key", "type": "string", "unique": true},
        {"name": "alias", "type": "string", "unique": true}]}]});
    let select = index_select(&model);
    assert_eq!(select.last().map(String::as_str), Some("alias"));
    let mut row = vec![serde_json::Value::Null; select.len()];
    row[0] = "3f2a9c1d-5b7e-4c0a-9d1e-2b3c4d5e6f70".into();
    row[1] = "SW-REF-24".into();
    row[select.len() - 1] = "OLD-7".into();
    let mut rows = Selected {
        columns: select,
        rows: vec![row],
    }
    .into_rows();
    assert_eq!(rows[0].names, ["OLD-7"]);
    rows.push(Row::test(
        "9b8c7d6e-0000-4000-8000-000000000002",
        "AB-12",
        "a.md",
        9,
        &[],
    ));
    let index = Index::new(rows, Default::default(), 1);
    let ext = Row::test(
        "e5e5e5e5-0000-4000-8000-000000000003",
        "REG-5",
        "c.md",
        1,
        &[],
    );
    let others = [Names::of_rows("other", 1, &[ext])];
    let html = render_read(
        "SW-REF-24, REF-24, OLD-7, REG-5, 3f2a9c1d, e5e5e5e5; 42-AB-12, BUG-1.",
        &Keys,
        false,
        Some((&rules, Which::All)),
        &|k| names_an_item(&index, &others, k),
    );
    let links: Vec<&str> = (html.split("href=\"").skip(1))
        .filter_map(|h| h.split('"').next())
        .collect();
    assert_eq!(
        links,
        [
            "https://issues.example.com/browse/REF-24",
            "https://wiki.example.com/id/42-AB-12",
            "https://issues.example.com/browse/BUG-1",
        ],
        "{html}"
    );
    // Plain text, by the same rule.
    let found = rules.find("REG-5 and 0badcafe", Which::All, &|k| {
        names_an_item(&index, &others, k)
    });
    assert!(plain_read("REG-5 and 0badcafe", &found).starts_with("REG-5 and <a "));
}

/// <tyr-item id="7629a41f-f849-4fd4-90f7-958b5398ed6c" type="unittest">
/// Every heading level, 1–6, is drawn in the serif, and levels 4–6 at the text's own
/// size, never the browser's smaller ones; a code block's code keeps the block's size;
/// the rich editor carries the class `md`, so it shares these rules.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn headings_are_never_smaller_than_text() {
    let css = include_str!("../../static/tyr.css");
    let rule = |sel: &str| {
        css.lines()
            .find(|l| l.starts_with(&format!("{sel} {{")))
            .unwrap_or_else(|| panic!("no rule for {sel}"))
    };
    let all = rule(".md h1, .md h2, .md h3, .md h4, .md h5, .md h6");
    assert!(all.contains("font-family: var(--serif)"), "{all}");
    assert!(all.contains("color: var(--text)"), "{all}");
    let small = rule(".md h4, .md h5, .md h6");
    assert!(small.contains("font-size: 1em;"), "{small}");
    // No other rule naming `.md h4`–`h6` gives it a size of its own.
    for line in css.lines().filter(|l| l.contains("font-size")) {
        let sel = line.split('{').next().unwrap_or("");
        for h in [".md h4", ".md h5", ".md h6"] {
            assert!(
                !sel.contains(h) || line == small,
                "{h} sized elsewhere: {line}"
            );
        }
    }
    let code = rule(".md pre.code code, pre.code code");
    assert!(code.contains("font-size: inherit"), "{code}");
    assert!(
        include_str!("../wysiwyg.rs").contains("<div class=\"rich md\""),
        "the rich editor shares the Markdown rules"
    );
}

/// <tyr-item id="fb8f22d3-926f-44fa-b6cc-488f6933f352" type="unittest">
/// A link's label with a bracket in a code span, as a title gives it, is read whole, and
/// escaped characters as themselves.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn a_label_with_a_bracket_in_code() {
    let html = inline(r"[Ends at `]` \[°C\] \*a\*](https://x.org) now", &());
    assert!(
        html.ends_with(">Ends at <code>]</code> [°C] *a*</a> now"),
        "{html}"
    );
}

/// <tyr-item id="d3f5ce9a-b7b6-4724-8d7a-2c03f7e20b93" type="unittest">
/// A message shows what stands between two backticks as code and nothing else as markup:
/// tags, emphasis, links and quotes stay text, in the code too, and a backtick without
/// its pair is shown; every error the web UI draws, a notice, a problem and a filter's
/// goes that way.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn messages_show_commands_as_code() {
    for (said, html) in [
        (
            "no key 'A'; `tyr list -q 'a < 2'` shows them, `tyr set A key=B` sets one",
            "no key &#39;A&#39;; <code>tyr list -q &#39;a &lt; 2&#39;</code> shows them, <code>tyr set A key=B</code> sets one",
        ),
        (
            "<b>*x*</b> [a](javascript:b) `<img src=x onerror=\"y\">`",
            "&lt;b&gt;*x*&lt;/b&gt; [a](javascript:b) <code>&lt;img src=x onerror=&quot;y&quot;&gt;</code>",
        ),
        ("a ` alone, <i>", "a ` alone, &lt;i&gt;"),
        ("`` and `a` and `b", "`` and <code>a</code> and `b"),
        ("", ""),
    ] {
        assert_eq!(code_spans(said), html);
    }
    // No message is drawn as it came.
    for (file, src) in [
        ("build", include_str!("../build.rs")),
        ("edit", include_str!("../edit.rs")),
        ("form", include_str!("../itemize/form.rs")),
        ("model", include_str!("../model.rs")),
        ("summary", include_str!("../model/summary.rs")),
        ("moving", include_str!("../moving.rs")),
        ("search", include_str!("../search.rs")),
        ("shell", crate::shell::SOURCE),
        ("views", crate::views::SOURCE),
    ] {
        for line in src
            .lines()
            .filter(|l| l.contains("view!") || l.contains("class="))
        {
            for class in ["error-text", "\"msg\"", "\"toast\"", "filter-error"] {
                let raw = [
                    "{e}",
                    "{e.message}",
                    "{d.message}",
                    "{m}",
                    "{message}",
                    "{t.text}",
                ];
                assert!(
                    !line.contains(class)
                        || !raw.iter().any(|r| line.contains(&format!(">{r}<"))),
                    "{file}: {line}"
                );
            }
        }
    }
}

/// <tyr-item id="bfa67163-296a-4fbf-9479-5fb5ddc903b3" type="unittest">
/// A table or list whose query fails says why where it is read, below the rows written
/// before or in their place, each reason once and escaped: by the check's words for a
/// query (one with entities too) or a project the model does not name, and by the
/// tag's own attributes; the words are those of a real check; one that does not fail says nothing, and an editor's text
/// never holds the reason.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_says_why_its_query_fails() {
    struct Failing(Vec<QueryFails>);
    impl Resolve for Failing {
        fn item(&self, _: &str) -> Option<(String, String)> {
            None
        }
        fn query_fails(&self, attrs: &str) -> Option<String> {
            why_query_fails(attrs, &self.0)
        }
    }
    let r = Failing(
        [
            (
                "invalid-query",
                "<tyr-query q='a < \"b\"'>: unknown variable 'a', see `tyr <b>`\n| a <",
            ),
            (
                "unknown-project",
                "query names project 'ann/x', which the model does not list under externals",
            ),
            ("invalid-query", "<tyr-query q='text'> looks for something"),
            ("stale-table", "<tyr-table> has no text"),
        ]
        .iter()
        .filter_map(|(code, message)| query_fails(code, message))
        .collect(),
    );
    assert_eq!(r.0.len(), 2);
    let why = "<p><span class=\"muted\">(query: unknown variable &#39;a&#39;, see <code>tyr &lt;b&gt;</code>)</span></p>";
    let table = |inner: &str| format!("<tyr-table columns=\"key\">\n{inner}\n</tyr-table>");
    let bad = "<tyr-query q='a &lt; \"b\"'/>";
    // The check itself, whose words these are.
    let dir = std::env::temp_dir().join(format!("tyr-web-fails-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), "items:\n  - name: r\n").unwrap();
    let queries = ["q='nope == \"x\"'", "q='true' project=\"ann/x\""];
    let tables: String = (queries.iter())
        .map(|q| format!("<tyr-table columns=\"title\">\n<tyr-query {q}/>\n</tyr-table>\n"))
        .collect();
    std::fs::write(
        dir.join("a.md"),
        format!("<tyr-item id=\"00000000-0000-4000-8000-000000000001\" type=\"r\">\nA.\n{tables}</tyr-item>\n"),
    )
    .unwrap();
    let mut ws = tyr_core::api::Workspace::open(&dir, tyr_core::api::Access::ReadOnly).unwrap();
    let check = tyr_core::api::ops::find("check").unwrap();
    let said = check.run(&mut ws, serde_json::json!({})).unwrap().to_json();
    let known: Vec<QueryFails> = (said["diagnostics"].as_array().unwrap().iter())
        .filter_map(|d| query_fails(d["code"].as_str()?, d["message"].as_str()?))
        .collect();
    for (q, why) in queries
        .iter()
        .zip(["unknown variable 'nope'", "project 'ann/x' is not"])
    {
        let got = why_query_fails(q, &known);
        assert!(
            got.as_deref().is_some_and(|w| w.starts_with(why)),
            "{q}: {said}"
        );
    }
    drop(ws);
    let _ = std::fs::remove_dir_all(&dir);
    // In the table's place, once; below the rows it has.
    let html = render(&table(&format!("{bad}\n{bad}")), &r, false);
    assert_eq!(html.matches(why).count(), 1, "{html}");
    assert!(!html.contains("<table"), "{html}");
    let html = render(
        &table(&format!("{bad}\n\n| Key |\n| --- |\n| A-1 |\n")),
        &r,
        false,
    );
    assert!(
        html.find("<table").unwrap() < html.find(why).unwrap(),
        "{html}"
    );
    // A list; a project; what the attributes say.
    let list = format!("<tyr-list>\n{bad}\n</tyr-list>");
    assert!(render(&list, &r, false).contains(why));
    for (query, says) in [
        (
            "<tyr-query q='true' project=\"ann/x\"/>",
            "(query: project &#39;ann/x&#39; is not listed",
        ),
        ("<tyr-query sort=\"key\"/>", "needs a q attribute"),
        (
            "<tyr-query q='true' limit=\"0\"/>",
            "it takes a number above 0",
        ),
    ] {
        let html = render(&table(query), &r, false);
        assert!(html.contains(says), "{html}");
    }
    assert!(!render(&table("<tyr-query q='true'/>"), &r, false).contains("(query:"));
    assert!(!render(&table(bad), &(), false).contains("(query:"));
    assert!(!include_str!("../wysiwyg.rs").contains("markdown_read"));
}

/// <tyr-item id="653a9e87-3a4e-404a-bc4a-fc6f508e059f" type="unittest">
/// Above a table in an item's text stands what the server says of it, known by its queries as
/// written, entities, limits and a broken attribute included; one it says nothing of, and
/// one in an editor or a diff, keeps the word "table".
/// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
/// </tyr-item>
#[test]
fn a_table_says_what_it_asks() {
    struct Known(Vec<tyr_core::refs::Written>);
    impl Resolve for Known {
        fn item(&self, _: &str) -> Option<(String, String)> {
            None
        }
        fn table(&self, key: &str) -> Option<tyr_core::refs::Caption> {
            Some(self.0.iter().find(|t| t.key == key)?.caption.clone())
        }
    }
    let dir = std::env::temp_dir().join(format!("tyr-web-asks-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("tyr-model.yaml"), "items:\n  - name: r\n").unwrap();
    let tables = [
        ("<tyr-query q='type == &apos;r&apos;' limit=\"3\"/>", "1 item · at most 3 where type == &#39;r&#39;"),
        (
            "<tyr-ref target=\"00000000-0000-4000-8000-000000000001\"/>\n<tyr-query q=\"1 &lt; 0\"/>\n<tyr-query q='false'/>",
            "nothing found · where 1 &lt; 0 · and 1 more query and 1 row by reference",
        ),
        ("<tyr-query q='true' limit=\"0\"/>", "not known"),
    ]
    .map(|(inner, line)| {
        let t = format!("<tyr-table columns=\"type\">\n{inner}\n</tyr-table>");
        (t, line)
    });
    let text: Vec<&str> = tables.iter().map(|t| t.0.as_str()).collect();
    let id = "00000000-0000-4000-8000-000000000001";
    let item = format!(
        "<tyr-item id=\"{id}\" type=\"r\">\nA.\n\n{}\n</tyr-item>\n",
        text.join("\n\n")
    );
    std::fs::write(dir.join("a.md"), item).unwrap();
    let ws = tyr_core::api::Workspace::open(&dir, tyr_core::api::Access::ReadOnly).unwrap();
    let shown = tyr_core::api::check::shown::shown(&ws, Vec::new()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(shown.tables.len(), 3);
    let r = Known(shown.tables);
    for (t, line) in &tables {
        let html = render(t, &r, false);
        assert!(
            html.contains(&format!("\">{line} · its rows"))
                || html.contains(&format!("\">{line}<")),
            "{line}: {html}"
        );
        assert!(render(t, &(), false).contains("label\">table</div>"));
    }
    let other = render(
        "<tyr-table columns=\"type\">\n<tyr-query q='x'/>\n</tyr-table>",
        &r,
        false,
    );
    assert!(other.contains("label\">table</div>"), "{other}");
}

/// <tyr-item id="87f8f0e7-c9fc-41c6-bc9b-5f477276519a" type="unittest">
/// In the editor, a list or table of items not written yet is a frame naming what it
/// is, its query and the items it names, saying that `tyr check --fix` fills it when the
/// text is saved; one whose rows or references are written is rendered as before.
/// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
/// </tyr-item>
#[test]
fn unfilled_blocks_say_when_they_fill() {
    let table = "<tyr-table columns=\"key, title\">\n<tyr-query q='type == &apos;req&apos; &amp;&amp; a &lt; 2'/>\n</tyr-table>";
    let h = unfilled(table).unwrap();
    assert!(h.contains("class=\"tyr-block unfilled\""), "{h}");
    assert!(
        h.contains("Table of items · query <code>type == &#39;req&#39; &amp;&amp; a &lt; 2</code> · tyr check --fix fills it when you save"),
        "{h}"
    );
    let list =
        "<tyr-list>\n\n- <tyr-ref target=\"a\"/>\n- <tyr-ref target=\"b\"/>\n\n</tyr-list>";
    assert_eq!(
        unfilled(list).unwrap(),
        "<div class=\"tyr-block unfilled\"><div class=\"tyr-block-label\">List of items · 2 items named · tyr check --fix fills it when you save</div></div>"
    );
    let other = table.replace("<tyr-query ", "<tyr-query project=\"demo/lamp\" ");
    assert!(
        (unfilled(&other).unwrap()).contains(" · query of demo/lamp <code>type"),
        "{other}"
    );
    // Written: rendered as before.
    let rows = "<tyr-table columns=\"key\">\n<tyr-query q='true'/>\n| Key |\n| --- |\n| A-1 |\n</tyr-table>";
    assert_eq!(unfilled(rows), None);
    assert_eq!(
        unfilled("<tyr-list>\n\n- <tyr-ref target=\"a\">A-1</tyr-ref>\n\n</tyr-list>"),
        None
    );
    assert_eq!(
        unfilled("<tyr-list>\n<tyr-query q='true'>\n\n- A-1\n\n</tyr-query>\n</tyr-list>"),
        None
    );
    assert_eq!(unfilled("<div>\n</div>"), None);
    assert_eq!(unfilled("Text."), None);
}

/// <tyr-item id="a1e6f3e0-ef84-4fec-9cf8-541834e7de3d" type="unittest">
/// Bold and italic are drawn also one in the other and side by side, and a heading keeps
/// a `#` that belongs to its last word.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn marks_in_marks_are_drawn() {
    let p = |s: &str| render(s, &(), false).replace("<p>", "").replace("</p>", "");
    for (md, html) in [
        ("***a***", "<strong><em>a</em></strong>"),
        ("*a **b***", "<em>a <strong>b</strong></em>"),
        ("**a *b***", "<strong>a <em>b</em></strong>"),
        ("***a** b*", "<em><strong>a</strong> b</em>"),
        ("***a* b**", "<strong><em>a</em> b</strong>"),
        ("*a***b**", "<em>a</em><strong>b</strong>"),
        (
            "2 * 3 * 4 and *a `*` b*",
            "2 * 3 * 4 and <em>a <code>*</code> b</em>",
        ),
        ("**open", "**open"),
    ] {
        assert_eq!(p(md), html, "{md}");
    }
    assert!(render("## C#", &(), false).contains(">C#</h2>"));
    assert!(render("## Fix \\#", &(), false).contains(">Fix #</h2>"));
    assert!(render("## Fix ##", &(), false).contains(">Fix</h2>"));
}

/// <tyr-item id="c86be40c-bf42-43e5-b559-37406ca35c0d" type="unittest">
/// A reference to an item not found is missing only once the items are read: before, it shows
/// its text, else its short id, neither as missing nor as a link.
/// <tyr-link type="verifies" target="794bcaef-dc60-4495-aa11-1a26044c7173"></tyr-link>
/// </tyr-item>
#[test]
fn missing_only_once_the_items_are_read() {
    /// The items, before they are read.
    struct Unread;
    impl Resolve for Unread {
        fn item(&self, _: &str) -> Option<(String, String)> {
            None
        }
        fn read(&self) -> bool {
            false
        }
    }
    let gone = "See <tyr-ref target=\"deadbeef-0000\">SW-9</tyr-ref>.";
    let bare = "See <tyr-ref target=\"deadbeef-0000\"/>.";
    let html = render(gone, &Unread, false);
    assert!(html.contains("<span class=\"ref\">SW-9</span>"), "{html}");
    let html = render(bare, &Unread, false);
    assert!(
        html.contains("<span class=\"ref\">deadbeef</span>"),
        "{html}"
    );
    for text in [gone, bare] {
        let html = render(text, &(), false);
        assert!(html.contains("class=\"ref missing\""), "{html}");
    }
}

/// A text that is read in a view.
struct Read;
impl Resolve for Read {
    fn item(&self, t: &str) -> Option<(String, String)> {
        (t == "SW-1").then(|| (t.to_string(), "Brake".to_string()))
    }
    fn doc(&self, url: &str) -> Option<(String, String, String)> {
        (url.ends_with(".md")).then(|| ("?doc".into(), url.into(), String::new()))
    }
    fn reads(&self) -> Option<&str> {
        Some("t")
    }
}

fn web(url: &str, shown: &str) -> String {
    format!(
        "<a href=\"{}\" target=\"_blank\" rel=\"noreferrer\">{}</a>",
        escape(url),
        escape(shown)
    )
}

/// No link starts in another, in code or in a formula.
fn links_apart(html: &str) -> bool {
    ["a", "code", "math"].iter().all(|t| {
        html.split(&format!("<{t}"))
            .skip(1)
            .filter(|h| h.starts_with([' ', '>']))
            .all(|h| !h[..h.find(&format!("</{t}>")).unwrap()].contains("<a "))
    })
}

/// <tyr-item id="75f26bf2-6f8f-4f20-91e1-67feb432e6e7" type="unittest">
/// Web and mail addresses, bare or in angle brackets, are links to what they say by the
/// core's table; none in code, a formula, a link's text or a reference, and no other scheme
/// is led to.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn addresses_are_links() {
    for (md, want) in tyr_core::markdown::ADDRESS_CASES {
        let html = inline(md, &Read);
        let found: Vec<String> = (html.split("<a ").skip(1))
            .map(|a| format!("<a {}</a>", &a[..a.find("</a>").unwrap()]))
            .collect();
        let want: Vec<String> = want.iter().map(|(s, u)| web(u, s)).collect();
        assert_eq!(found, want, "{md}: {html}");
    }
    assert_eq!(
        inline(
            "[a](https://x.org/b_(c)) [b](<https://x.org/d e> \"t\")",
            &Read
        ),
        web("https://x.org/b_(c)", "a") + " " + &web("https://x.org/d e", "b")
    );
    for md in [
        "[https://a.org](https://b.org/)",
        "[see www.a.org and <https://c.org>](x.md)",
        "[SW-1: see https://a.org](x.md#a)",
        "[a [b](https://c.org) d](x.md)",
        "[![alt](https://a.org/i.png)](https://b.org)",
        "<tyr-ref target=\"SW-1\">[SW-1: https://a.org](x.md)</tyr-ref>",
        "[see <tyr-ref target=\"SW-1\"/>](x.md)",
        "`https://a.org` $https://a.org$ $`www.a.org`$",
        "[a[^1]](x.md)\n\n[^1]: https://n.org",
    ] {
        let html = render(md, &Read, false);
        assert!(links_apart(&html), "{md}: {html}");
    }
    for md in [
        "[a](javascript:alert(1))",
        "[a](JavaScript:alert(1))",
        "[a](<javascript:alert(1)>)",
        "[a](data:text/html,x)",
        "<javascript:alert(1)>",
        "[a](java\\script:alert(1))",
        "[a](//evil.org/x)",
    ] {
        let html = render(md, &Read, false);
        assert!(!html.contains("href"), "{md}: {html}");
    }
    for md in [
        "https://a.org/\"onclick=alert(1)",
        "https://a.org/'><script>",
        "<https://a.org/\"><script>",
        "[a](<https://a.org/\"><script>>)",
        "$\\text{<script>}$ $<script>$ `<script>`",
        "```<script> \"x\"\n<script>\n```",
        "[^<script>]\n\n[^<script>]: <script>",
        "$$\n<img src=x onerror=1> \\SI\n$$",
    ] {
        for r in [&Read as &dyn Resolve, &()] {
            let html = render(md, r, false);
            assert!(
                !html.contains("<script") && !html.contains("<img"),
                "{html}"
            );
            assert!(!html.contains("\"onclick"), "{html}");
        }
    }
}

/// <tyr-item id="abcb478c-0171-4145-990d-95d8c0751c05" type="unittest">
/// Emphasis passes over what holds its mark: an address with underscores, code, a formula, a
/// link; it is read as before around them.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn emphasis_passes_over_addresses_and_formulas() {
    let a = web("https://a.org/x_y_z", "https://a.org/x_y_z");
    for (md, want) in [
        ("https://a.org/x_y_z", a.clone()),
        ("_https://a.org/x_y_z b_", format!("<em>{a} b</em>")),
        (
            "**see `a**b` c**",
            "<strong>see <code>a**b</code> c</strong>".into(),
        ),
        (
            "_a [b_c](x_y) d_",
            "<em>a <span class=\"link\" title=\"x_y\">b_c</span> d</em>".into(),
        ),
        ("~~a `~~` b~~", "<del>a <code>~~</code> b</del>".into()),
        (
            "**latency <150 ms** and jitter >10",
            "<strong>latency &lt;150 ms</strong> and jitter &gt;10".into(),
        ),
        ("a_b_c and _d_", "a_b_c and <em>d</em>".into()),
    ] {
        assert_eq!(inline(md, &()), want, "{md}");
    }
    assert_eq!(
        inline("*a $b*c$ d*", &()),
        "<em>a <code class=\"math-written\">$b*c$</code> d</em>"
    );
}

/// <tyr-item id="c7ea2933-d7d7-44e6-99b2-448b996302d7" type="unittest">
/// Two spaces or more, or a backslash, at a line's end break the line, also in a list; at the
/// end of a paragraph they are nothing.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn spaces_at_a_lines_end_break_it() {
    assert_eq!(render("a  \nb \nc", &(), false), "<p>a<br>b  c</p>");
    assert_eq!(render("a   \nb  ", &(), false), "<p>a<br>b</p>");
    assert_eq!(render("a\\\nb", &(), false), "<p>a<br>b</p>");
    assert_eq!(
        render("- a  \n  b  \nc\n", &(), false)
            .matches("<br>")
            .count(),
        2
    );
    assert_eq!(inline("a  b", &()), "a  b");
}

/// <tyr-item id="9f357dee-1a0e-4dc9-bf0e-f88dfd14c16b" type="unittest">
/// A line that starts with code in three backticks is text, for the reader and the text
/// editor: what follows it is drawn, and does not become code.
/// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
/// </tyr-item>
#[test]
fn code_in_backticks_opens_no_block() {
    let md = "```a``` is shown\n\n# After\n\n```\n```b``` x\nc\n```\n\nEnd";
    let html = render(md, &Read, false);
    assert!(html.contains("<code>a</code> is shown"), "{html}");
    assert!(html.contains("After</h1>"), "{html}");
    assert!(html.contains("```b``` x\nc"), "{html}");
    let (bs, _) = crate::rich::blocks(md);
    let kinds: Vec<_> = bs.iter().map(|b| b.kind).collect();
    use crate::rich::Kind::*;
    assert_eq!(kinds, [Paragraph, Heading(1), Atom, Paragraph]);
}

/// <tyr-item id="e30ca473-1329-4639-94dd-6c44407755ca" type="unittest">
/// Where a text is read a code block has its language and title above it, as the terminal UI
/// shows them; an editor and a diff, which keep the text, show none.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
/// </tyr-item>
#[test]
fn code_blocks_are_labelled_where_they_are_read() {
    let label = |md: &str| {
        let html = render(md, &Read, false);
        let l = html
            .split_once("<div class=\"code-label\">")
            .map(|l| l.1.to_string());
        l.map(|l| l[..l.find("</div>").unwrap()].to_string())
    };
    for info in ["rust", "rust title=\"src/a.rs\"", "c++ {.x}"] {
        let md = format!("```{info}\nx\n```");
        assert_eq!(label(&md), Some(escape(&fence_words(info))), "{info}");
        assert!(!render(&md, &(), false).contains("code-label"));
    }
    assert_eq!(label("```\nx\n```"), None);
    assert_eq!(label("    x"), None);
}

/// <tyr-item id="11f3fb5a-9c69-4983-aadb-f3de9103811e" type="unittest">
/// Footnotes are numbered by their first reference and listed at the text's end, a number
/// leading to its note and the note back; a note of several paragraphs keeps them, one
/// without a reference leads nowhere, a reference without a note is text. Beside another
/// text's their ids differ.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn footnotes_are_numbered_and_listed() {
    let md = "One[^b], two[^a], one again[^b], none[^x].\n\n[^a]: Note *a*.\n[^b]: Note b[^c].\n\n    More.\n[^c]: c\n[^u]: unused\n\nEnd.";
    let html = render(md, &Read, false);
    let refs: Vec<&str> = (html.split("data-note=\"fn-t-").skip(1))
        .map(|r| &r[..r.find('"').unwrap()])
        .collect();
    assert_eq!(refs, ["1", "2", "1", "3"], "{html}");
    assert!(html.contains("none[^x]."), "{html}");
    assert!(
        html.contains("<p>End.</p><div class=\"footnotes\""),
        "{html}"
    );
    assert_eq!(html.matches(" id=\"ref-fn-t-1\"").count(), 1);
    for n in 1..=4 {
        let li = format!("<li id=\"fn-t-{n}\" value=\"{n}\"");
        let at = html.find(&li).unwrap_or_else(|| panic!("{n}: {html}"));
        let note = &html[at..at + html[at..].find("</li>").unwrap()];
        assert_eq!(note.contains("fn-back"), n < 4, "{note}");
    }
    assert!(
        html.contains("Note <em>a</em>.\u{a0}<a class=\"fn-back\""),
        "{html}"
    );
    assert!(
        html.contains("<p>More.\u{a0}<a class=\"fn-back\""),
        "{html}"
    );
    // In code it is no reference, and an editor shows label and note as written.
    assert!(render("`[^a]`\n\n[^a]: x", &Read, false).contains("<code>[^a]</code>"));
    let html = render(md, &(), false);
    assert!(
        html.contains("<sup class=\"fn\">b</sup>") && !html.contains("<ol>"),
        "{html}"
    );
    assert_ne!(text_id("a"), text_id("b"));
}

/// <tyr-item id="a5b9c430-dc96-45b2-a331-df89d20eda1f" type="unittest">
/// In a document that is drawn block by block the footnotes stay where they are written,
/// numbered as in the whole text, a note over several blocks with one number and one way
/// back.
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn footnotes_stay_in_place_in_blocks() {
    let text = "[^a]: First\n\nSee[^b] and[^a].\n\n[^b]: Two\n\n    paragraphs\n";
    let (body, noted) = Noted::take(text, "t").unwrap();
    let read = |t: &str| render(t, &WithNotes(&Read, &noted), false);
    noted.count(&body, &read);
    let lines: Vec<&str> = text.lines().collect();
    let at = |r: std::ops::Range<usize>| noted.in_place(r.start, &lines[r], &read);
    let first = at(0..1).unwrap();
    assert!(
        first.contains("value=\"2\"") && first.contains("First"),
        "{first}"
    );
    assert_eq!(at(2..3), None);
    let see = read(lines[2]);
    assert!(see.contains(">1</a>") && see.contains(">2</a>"), "{see}");
    let (two, more) = (at(4..5).unwrap(), at(6..7).unwrap());
    assert!(
        two.contains("value=\"1\"") && !two.contains("fn-back"),
        "{two}"
    );
    assert!(
        more.contains("<li class=\"goes-on\"><p>paragraphs\u{a0}<a"),
        "{more}"
    );
    assert!(Noted::take("No note[^a].", "t").is_none());
}

/// <tyr-item id="2429f107-339f-4dc4-aa21-2fd1d9fc5852" type="unittest">
/// What is a formula is the core's table's; where a text is read it is drawn, with its source
/// beside it as written, and one that isn't known stands as its source and says why. A price
/// and a shell's variables stay text.
/// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
/// </tyr-item>
#[test]
fn formulas_are_drawn_where_read() {
    use tyr_core::markdown::{BLOCK_CASES, MATH_CASES};
    for (md, want) in MATH_CASES {
        for r in [&Read as &dyn Resolve, &()] {
            let html = inline(md, r);
            let n = html.matches("<span class=\"math\"").count()
                + html.matches("<code class=\"math-written\"").count();
            assert_eq!(n, want.len(), "{md}: {html}");
            for w in want.iter() {
                assert!(html.contains(&escape(w)), "{md}: {html}");
            }
        }
    }
    for (md, want) in BLOCK_CASES {
        let html = render(md, &Read, false);
        let n = html.contains("<div class=\"math-block\"") || html.contains(">math (source)");
        assert_eq!(n, want.is_some(), "{md}: {html}");
    }
    // A table's own `|` is written `\|`.
    let html = render("| a |\n|---|\n| $P(A \\| B)$ `x\\|y` |", &Read, false);
    assert!(
        html.contains("data-src=\"$P(A | B)$\"") && html.contains("<code>x|y"),
        "{html}"
    );
    assert!(!html.contains('‖'), "{html}");
    let html = inline("$v^2$", &Read);
    assert_eq!(
        html,
        "<span class=\"math\" data-src=\"$v^2$\"><span class=\"math-src no-find\" aria-hidden=\"true\">$v^2$</span><math><msup><mi>v</mi><mn>2</mn></msup></math></span>"
    );
    assert_eq!(
        inline("$\\SI{5}{ms}$", &Read),
        "<code class=\"math-written\" title=\"Shown as written: tyr doesn&#39;t draw \\SI\">$\\SI{5}{ms}$</code>"
    );
    let html = render("$$\n\\SI{5}{ms}\n$$", &Read, false);
    assert!(
        html.contains("math (source): tyr doesn&#39;t draw \\SI</div>"),
        "{html}"
    );
    assert_eq!(
        render("```math\nv^2\n```", &Read, false),
        render("$$\nv^2\n$$", &Read, false)
    );
    let css = include_str!("../../static/tyr.css");
    for rule in [
        ".math > math, .math-wide { user-select: none;",
        ".math-wide { display: inline-block; max-width: 100%; overflow-x: auto;",
    ] {
        assert!(css.contains(rule), "{rule}");
    }
}

/// <tyr-item id="9e969815-4f52-484a-91e4-2d722c4860ca" type="unittest">
/// An editor and a diff show a formula's source, with its dollars: a changed exponent is
/// seen, and nothing drawn is written back.
/// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
/// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
/// <tyr-link type="verifies" target="d8f9809b-7aa3-4bac-9585-f5ee5656897e"></tyr-link>
/// </tyr-item>
#[test]
fn formulas_are_source_in_editors_and_diffs() {
    let md = "a $v^2$ b\n\n$$\nv^2\n$$\n\n```math\nv^3\n```";
    assert_eq!(
        render(md, &(), false),
        "<p>a <code class=\"math-written\">$v^2$</code> b</p><pre class=\"code\"><code>$$\nv^2\n$$</code></pre><pre class=\"code\" data-lang=\"math\"><code>v^3</code></pre>"
    );
    let all: String = leaves(md, &())
        .iter()
        .map(|l| l.html.clone() + "\n")
        .collect();
    assert!(
        all.contains("$v^2$") && all.contains("$$\nv^2\n$$\nv^3"),
        "{all}"
    );
    assert!(!all.contains("<math"));
}

/// <tyr-item id="08252006-3411-47da-af62-aa24dc4d169b" type="unittest">
/// Marks that never end, many of them, cost a paragraph no more than a time in proportion to
/// its length: 80 kB of each is drawn at once.
/// <tyr-link type="verifies" target="20ec2334-efbe-45c9-ad6d-08df5c617260"></tyr-link>
/// <tyr-link type="verifies" target="31a3708f-56db-43ba-a54a-816b9f210fea"></tyr-link>
/// </tyr-item>
#[test]
fn unclosed_marks_are_drawn_at_once() {
    let nested = "*a [".repeat(30) + "x" + &"](u) *b".repeat(30);
    assert!(inline(&nested, &Read).contains('x'));
    for (mark, times) in [
        ("$`a ", 20_000),
        ("$a ", 26_000),
        ("[a ", 26_000),
        ("`a ``b ", 11_000),
        ("www.a ", 13_000),
        ("[^a ", 20_000),
        ("_a ", 26_000),
        ("$x$ ", 20_000),
    ] {
        let text = mark.repeat(times);
        let start = std::time::Instant::now();
        let html = inline(&text, &Read);
        assert!(html.len() >= text.trim_end().len(), "{mark}");
        // Far above what it takes; the square of the length is minutes in this build.
        assert!(
            start.elapsed().as_secs() < 20,
            "{mark}: {:?}",
            start.elapsed()
        );
    }
}
