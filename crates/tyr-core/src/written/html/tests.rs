//! Tests of the page: that it says what the Markdown says, and that no text becomes markup.

use std::collections::HashSet;

use super::*;
use crate::api::report::{ReportArgs, ReportResult, report};
use crate::api::{Access, Workspace};
use crate::vcs::testing::{git, has_git};

/// What the page `html` holds, read strictly: an element, attribute or address that no page has,
/// an element not closed, a second `id` and a link to nowhere each fail.
pub(crate) struct Seen {
    /// The text of `main` and of `header` but its heading, a space for each tag.
    pub text: String,
    /// The `id` and the address of each link, as text.
    pub ids: HashSet<String>,
    pub links: Vec<String>,
}

const ELEMENTS: &str = "html head meta title style body header nav main h1 h2 h3 dl dt dd p ul li b \
                        a code pre small div table thead tbody tr th td blockquote ins del br";

fn decoded(t: &str) -> String {
    let mut out = String::new();
    let mut rest = t;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let (name, after) = rest[at + 1..].split_once(';').unwrap_or(("", rest));
        out.push(match name {
            "amp" => '&',
            "lt" => '<',
            "gt" => '>',
            "quot" => '"',
            other => (other.strip_prefix('#').and_then(|n| n.parse().ok()))
                .and_then(char::from_u32)
                .unwrap_or_else(|| panic!("a bare & before {after:.40}")),
        });
        rest = after;
    }
    out + rest
}

pub(crate) fn seen(html: &str) -> Seen {
    let start = format!("{START}{MARKER}\n<html lang=\"en\">");
    assert!(html.starts_with(&start), "{html:.100}");
    let mut rest = &html[START.len() + MARKER.len()..];
    let (mut text, mut ids, mut links) = (String::new(), HashSet::new(), Vec::new());
    let mut open: Vec<&str> = Vec::new();
    while let Some(at) = rest.find('<') {
        let shown = ["header", "main"].iter().any(|t| open.contains(t)) && !open.contains(&"h1");
        if shown {
            text.push_str(&decoded(&rest[..at]));
            text.push(' ');
        }
        // No attribute holds a `>`: it is escaped there.
        let end = at + rest[at..].find('>').expect("the end of a tag");
        let tag = &rest[at + 1..end];
        rest = &rest[end + 1..];
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(open.pop(), Some(name), "before {rest:.80}");
            // In a block of code its sign says what changed, as in the Markdown.
            if MARKS.iter().any(|(tag, _)| *tag == name) && !open.contains(&"pre") {
                text.push_str(END);
            }
            continue;
        }
        let (name, attributes) = tag.split_once(' ').unwrap_or((tag, ""));
        assert!(ELEMENTS.split(' ').any(|e| e == name), "<{tag}>");
        if let Some((_, sign)) = MARKS.iter().find(|(tag, _)| *tag == name)
            && !open.contains(&"pre")
        {
            text.push_str(sign);
        }
        if !["meta", "br"].contains(&name) {
            open.push(name);
        }
        let mut parts = attributes.split('"');
        while let Some(attribute) = parts.next().map(str::trim).filter(|a| !a.is_empty()) {
            let value = decoded(parts.next().expect("a value in quotes"));
            match (name, attribute) {
                ("tr" | "h2" | "h3", "id=") => assert!(ids.insert(value), "twice: <{tag}>"),
                ("a", "href=") => links.push(value),
                ("b", "class=") => assert!(["ok", "warn", "err"].contains(&&*value), "<{tag}>"),
                ("div" | "th" | "td", "class=") => assert!(["t", "n", "l"].contains(&&*value)),
                ("html", "lang=") | ("nav", "aria-label=") => {}
                ("meta", "charset=" | "name=" | "content=" | "http-equiv=") => {}
                _ => panic!("<{tag}>"),
            }
        }
    }
    assert!(open.is_empty(), "{open:?}");
    for l in links.iter().filter(|l| *l != KNOWN_ISSUES) {
        let to = l.strip_prefix('#').unwrap_or_else(|| panic!("out: {l}"));
        let to = percent_decoded(to);
        assert!(ids.contains(&to), "a link to nowhere: {l}");
    }
    Seen { text, ids, links }
}

fn percent_decoded(t: &str) -> String {
    let mut bytes = Vec::new();
    let mut parts = t.split('%');
    bytes.extend(parts.next().unwrap_or_default().bytes());
    for p in parts {
        bytes.push(u8::from_str_radix(&p[..2], 16).unwrap());
        bytes.extend(p[2..].bytes());
    }
    String::from_utf8(bytes).unwrap()
}

/// What stands for the start of a mark of changed words, and for its end.
const MARKS: [(&str, &str); 2] = [("del", "⊖"), ("ins", "⊕")];
const END: &str = "⊗";

/// The words of `text` in order, and the signs that say something, without the lines that open
/// or close a block of code.
fn words(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let inner = line.trim_start_matches(|c: char| c == '>' || c.is_whitespace());
        if inner.starts_with("```") || inner.starts_with("~~~") {
            continue;
        }
        let mut word = String::new();
        for c in line.chars().chain([' ']) {
            if c.is_alphanumeric() {
                word.push(c);
                continue;
            }
            if !word.is_empty() {
                out.push(std::mem::take(&mut word));
            }
            if "→←−…+%=<>/-⊖⊕⊗".contains(c) {
                out.push(c.to_string());
            }
        }
    }
    out
}

/// The Markdown `md` as the text a reader sees, without the signs of its tables, lists and
/// quotes, a [`MARKS`] sign where a mark of changed words starts and ends.
fn shown(md: &str) -> String {
    let mut out = String::new();
    // Below the marker and the heading, in which the two differ.
    for l in md.lines().skip(2) {
        let start = l.trim_start();
        if start.starts_with("|---") {
            continue;
        }
        let quoted = start.strip_prefix('>');
        let mut l = match quoted {
            Some(rest) => rest.to_string(),
            None => start.strip_prefix("- ").unwrap_or(start).to_string(),
        };
        for (tag, sign) in MARKS {
            l = l.replace(&format!("<{tag}>"), sign);
            l = l.replace(&format!("</{tag}>"), END);
        }
        for tag in ["details", "summary", "br", "pre", "code"] {
            l = l.replace(&format!("<{tag}>"), " ");
            l = l.replace(&format!("</{tag}>"), " ");
        }
        if let Some(at) = l.find("<pre lang=\"") {
            l.truncate(at);
        }
        for (sign, c) in [("&lt;", "<"), ("&gt;", ">"), ("&#160;", " ")] {
            l = l.replace(sign, c);
        }
        out.push_str(&l.replace("&amp;", "&"));
        out.push('\n');
    }
    out
}

/// Assert that the page of `r` is well made and says the words of its Markdown in their order.
/// Every validation case is looked at (`api/cases.rs`).
pub(crate) fn assert_same_words(r: &ReportResult) {
    let (md, html) = (r.markdown(), r.html());
    let title = escaped(&r.tree().page_title);
    assert!(
        html.contains(&format!("<h1>{title}</h1>")) && html.contains(&format!("<title>{title}<"))
    );
    let (md, page) = (words(&shown(&md)), words(&seen(&html).text));
    if let Some(k) = (0..md.len().max(page.len())).find(|k| md.get(*k) != page.get(*k)) {
        let near =
            |w: &[String]| w[k.saturating_sub(8).min(w.len())..(k + 8).min(w.len())].join(" ");
        panic!("Markdown: {}\nthe page: {}", near(&md), near(&page));
    }
}

const SCRIPT: &str = "<script>alert(1)</script>";
const IMAGE: &str = "\"><img/src=x/onerror='alert(2)'>";

/// The brake example in a repository with markup in every text that is the user's, changed after
/// its commit.
fn hostile() -> Option<(tempfile::TempDir, Workspace)> {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return None;
    }
    let (top, root) = crate::disk::tests::brake();
    let change = |file: &str, pairs: &[(&str, &str)]| {
        let path = root.join(file);
        let mut text = std::fs::read_to_string(&path).unwrap();
        for (from, to) in pairs {
            assert!(text.contains(from), "{file}: {from}");
            text = text.replace(from, to);
        }
        std::fs::write(path, text).unwrap();
    };
    let name = format!("name: 'Brake {SCRIPT} & &lt;'");
    change("tyr-model.yaml", &[("name: Brake controller", &name)]);
    let req = "requirements/software/brake-sw.md";
    change(
        req,
        &[
            ("SW-BRK-2</", &format!("SW-{IMAGE}</")),
            (
                "### Brake light output",
                "### Brake `<b>` | \u{202e}thgil\u{1b}[31m åäö 漢字",
            ),
        ],
    );
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "First"]);
    let more = format!(
        "漢字 {SCRIPT}\n\n[a](javascript:alert(3)) &lt;b&gt; {IMAGE}\n\n```html\n{SCRIPT}\n```"
    );
    change(req, &[("漢字", &more)]);
    change(
        "test-results/run.log",
        &[("note=\"", "note=\"&lt;script&gt;alert(4)&lt;/script&gt; ")],
    );
    let file = "requirements/software/a&b 'c.md";
    std::fs::rename(root.join(req), root.join(file)).unwrap();
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    Some((top, ws))
}

/// <tyr-item id="ea55282d-9b07-4b96-ae40-6473b84b1075" type="unittest">
/// Of a project whose name, titles, texts, key, file name and results hold scripts, tags with
/// handlers, quotes, a `javascript:` address, an escape character and a sign that turns the
/// direction, the page of a baseline with a run and of a change holds only elements and attributes
/// of tyr's, each closed, no link out of the page, and all of it as text, the two signs
/// shown as signs that can't be; its policy lets nothing load, and it holds no tag of tyr's.
/// <tyr-link type="verifies" target="ab94c9f6-adff-429c-bd06-31b46c26a437"></tyr-link>
/// </tyr-item>
#[test]
fn hostile_text_stays_text() {
    let Some((_top, ws)) = hostile() else { return };
    let run = ReportArgs {
        events: vec!["test-results/hil.xml".into(), "test-results/run.log".into()],
        since: Some("HEAD".into()),
        ..Default::default()
    };
    let change = ReportArgs {
        base: Some("HEAD".into()),
        ..Default::default()
    };
    for (args, holds) in [(run, "alert(4)"), (change, "javascript:alert(3)")] {
        let html = report(&ws, &args).unwrap().html();
        let page = seen(&html);
        assert!(
            !html.contains("<script") && !html.contains("<img"),
            "{html}"
        );
        assert!(html.contains(&format!("content=\"{POLICY}\"")));
        assert!(!html.contains(['\u{1b}', '\u{202e}']));
        assert!(!super::super::no_tags::holds_tag(&html));
        for text in [
            holds,
            "onerror='alert(2)'",
            "Brake `<b>` | \u{fffd}thgil\u{fffd}[31m åäö 漢字",
        ] {
            assert!(page.text.contains(text), "{text}: {}", page.text);
        }
        let title = "<title>Brake &lt;script&gt;alert(1)&lt;/script&gt; &amp; &amp;lt;: ";
        assert!(html.contains(title), "{html:.1500}");
    }
}

fn section(title: &str, body: Vec<Block>) -> Block {
    Block::Section(Section {
        folded: true,
        title: say(title),
        count: say("1 item; 2 of it"),
        body,
    })
}

fn of(blocks: Vec<Block>, shared: &[&str]) -> Report {
    Report {
        title: "tyr report: baseline".into(),
        page_title: "P: baseline report".into(),
        shared: shared.iter().map(|s| s.to_string()).collect(),
        blocks,
        last: None,
    }
}

/// <tyr-item id="330ca6a3-6fd2-4518-8a01-3083a33d30fd" type="unittest">
/// A name leads to the item's row in the list and from there to its first row in the trace, also
/// one with letters that an address escapes; one listed twice, one that two items have, one with
/// white space, one of another project, a `%` or the start of another anchor and one not in the report are no link, and no
/// `id` stands twice, also of two sections with one title or none that an anchor can have.
/// <tyr-link type="verifies" target="378de215-8699-4e19-87b6-5cbc4fe100ea"></tyr-link>
/// </tyr-item>
#[test]
fn names_lead_to_their_place() {
    let all = [
        "A-1", "Ä/2", "twice", "twice", "both", "a b", "50%", "s.items", "t.A-1", "x\"y",
    ];
    let rows = |at: At| -> Vec<Vec<Line>> {
        let name = |n: &str| Line(vec![Inline::Item(n.into(), at)]);
        all.iter().map(|n| vec![name(n)]).collect()
    };
    let trace = (0..2).flat_map(|_| rows(At::Trace)).collect();
    let html = page(&of(
        vec![
            Block::Para(
                item("A-1")
                    .say(" ")
                    .and(item("gone"))
                    .say(" ")
                    .and(item("p:A-1")),
            ),
            section(
                "Items",
                vec![Block::Table(Table::new(["Item"], rows(At::Home)))],
            ),
            section("Trace", vec![Block::Table(Table::new(["Item"], trace))]),
            section("Items", vec![Block::Para(item("Ä/2"))]),
            section("試験", vec![Block::Para(item("both").and(item("twice")))]),
        ],
        &["both"],
    ));
    let page = seen(&html);
    let mut ids: Vec<&str> = page.ids.iter().map(String::as_str).collect();
    ids.sort_unstable();
    assert_eq!(
        ids,
        [
            "A-1",
            "s._1",
            "s.items",
            "s.items._2",
            "s.trace",
            "t.A-1",
            "t.x\"y",
            "t.Ä/2",
            "x\"y",
            "Ä/2"
        ]
    );
    let count = |to: &str| page.links.iter().filter(|l| *l == to).count();
    // Above, and in its two rows of the trace.
    assert_eq!(count("#A-1"), 3);
    assert_eq!((count("#t.A-1"), count("#t.%C3%84%2F2")), (1, 1));
    assert_eq!((count("#%C3%84%2F2"), count("#x%22y")), (3, 2));
    assert_eq!(page.links.len(), 4 + 3 + 3 + 3 + 2, "{:?}", page.links);
    assert!(
        html.contains("<p><a href=\"#A-1\">A-1</a> <code>gone</code> <code>p:A-1</code></p>"),
        "{html}"
    );
    assert!(html.contains("<li><a href=\"#s.trace\">Trace</a> <small>1 item</small></li>"));
}

/// <tyr-item id="8e516f79-b970-495f-9d95-970419984a11" type="unittest">
/// The names that two items have, now or before: a key given to another item, the key of a removed
/// item taken again, and a name both have; not a name that one item kept.
/// <tyr-link type="verifies" target="378de215-8699-4e19-87b6-5cbc4fe100ea"></tyr-link>
/// </tyr-item>
#[test]
fn a_name_of_two_items_is_no_link() {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (_top, root) = crate::disk::tests::brake();
    git(&root, &["init", "-q"]);
    git(&root, &["add", "-A"]);
    git(&root, &["commit", "-qm", "First"]);
    // SW-BRK-1 takes the key of SW-BRK-2, which gets another.
    let path = root.join("requirements/software/brake-sw.md");
    let text = std::fs::read_to_string(&path).unwrap();
    let text = text
        .replace("SW-BRK-2</", "SW-BRK-9</")
        .replace("SW-BRK-1</", "SW-BRK-2</");
    std::fs::write(&path, text).unwrap();
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    for (since, base) in [(Some("HEAD"), None), (None, Some("HEAD"))] {
        let args = ReportArgs {
            since: since.map(Into::into),
            base: base.map(Into::into),
            ..Default::default()
        };
        let r = report(&ws, &args).unwrap();
        let shared: Vec<&str> = r.shared_names.iter().map(String::as_str).collect();
        assert_eq!(shared, ["SW-BRK-2"]);
        let page = seen(&r.html());
        assert!(!page.ids.contains("SW-BRK-2"));
        assert!(page.ids.contains("SW-BRK-9"));
        assert_same_words(&r);
    }
}

/// <tyr-item id="40cfd22f-2b82-48b4-851b-6ebc12a7ed44" type="unittest">
/// An item with the key of another project's item, both changed since the base, keeps its place, and
/// the new link to the other one, told with its project, leads to that one, also when
/// the working tree gives it the name of a third; the item whose key was the value of another
/// item's ordinary field keeps its place too. A change report of two versions names the
/// project as the later one does, whatever the working tree says.
/// <tyr-link type="verifies" target="378de215-8699-4e19-87b6-5cbc4fe100ea"></tyr-link>
/// <tyr-link type="verifies" target="68c2ce33-0819-44d2-a9bc-a4ff0ed4cd3a"></tyr-link>
/// </tyr-item>
#[test]
fn another_project_s_item_is_another() {
    if !has_git() {
        eprintln!("git is not installed: skipped");
        return;
    }
    let (top, root) = crate::disk::tests::brake();
    let change = |file: &std::path::Path, from: &str, to: &str| {
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains(from), "{from}");
        std::fs::write(file, text.replace(from, to)).unwrap();
    };
    let (sw, sys) = (
        root.join("requirements/software/brake-sw.md"),
        root.join("requirements/system/brake.md"),
    );
    let model = root.join("tyr-model.yaml");
    let customers = root.with_file_name("brake-customer-reqs");
    let customers = customers.join("requirements/customer.md");
    let link = "<tyr-link type=\"satisfies\" target=\"bb96ba9b-";
    let standard = "ISO 26262 functional safety";
    change(&sw, "SW-BRK-2</", "CUS-BRK-3</");
    change(&sys, link, "<!-- bb96ba9b-");
    change(&sys, standard, "SW-BRK-1</tyr-field> <!--");
    let top = top.path();
    git(top, &["init", "-q"]);
    git(top, &["add", "-A"]);
    git(top, &["commit", "-qm", "First"]);
    change(&sys, "<!-- bb96ba9b-", link);
    change(&sys, "SW-BRK-1</tyr-field> <!--", standard);
    change(&sw, "brake software shall", "brake software always shall");
    change(&customers, "shall", "always shall");
    change(&model, "name: Brake controller", "name: Later");
    git(top, &["add", "-A"]);
    git(top, &["commit", "-qm", "Second"]);
    change(&model, "name: Later", "name: Draft");
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let args = ReportArgs {
        base: Some("HEAD~1".into()),
        head: Some("HEAD".into()),
        ..Default::default()
    };
    let r = report(&ws, &args).unwrap();
    assert_eq!(r.project.as_deref(), Some("Later"));
    let (html, page) = (r.html(), seen(&r.html()));
    assert!(r.shared_names.is_empty(), "{:?}", r.shared_names);
    for name in ["CUS-BRK-3", "SW-BRK-1"] {
        assert!(page.ids.contains(name), "{name}: {:?}", page.ids);
    }
    let told = concat!(
        "link added: <code>satisfies</code> → ",
        "<a href=\"#tyr%2Fbrake-customer-reqs%3ACUS-BRK-3\">tyr/brake-customer-reqs:CUS-BRK-3</a>"
    );
    assert!(html.contains(told), "{html}");
    assert_same_words(&r);

    // Named otherwise in the working tree, as another item is in the versions: the same page.
    change(&customers, "CUS-BRK-2</", "CUS-BRK-0</");
    change(&customers, "CUS-BRK-3</", "CUS-BRK-2</");
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let html = report(&ws, &args).unwrap().html();
    let other = "tyr/brake-customer-reqs:CUS-BRK-2</code> Short";
    assert!(html.contains(other), "{html}");
    assert!(html.contains(told), "{html}");
}

/// <tyr-item id="ecc70c21-d3cd-4912-bf27-1eaf149f66bb" type="unittest">
/// The page's style is at most 3,000 bytes, names no address and no file, and takes each of its
/// colours from the web UI; it has the dark colours on a screen alone, no contents in print and a
/// frame that scrolls for a table, where a long word may break on paper; the page has no script, and the text of a change keeps its lines: an
/// empty one before a block of code, a heading bold, a row of a table and code in the letters of
/// code, each changed line of code with its sign, and no end of a line of Windows'.
/// <tyr-link type="verifies" target="db5fa453-0ba2-42d9-b555-293c1b36104e"></tyr-link>
/// </tyr-item>
#[test]
fn the_page_is_small_and_plain() {
    assert!(STYLE.len() <= 3000, "{}", STYLE.len());
    for rule in [
        "@media screen and (prefers-color-scheme:dark){",
        "@media print{",
        "nav{display:none}",
        ".t{overflow-x:auto;",
    ] {
        assert!(STYLE.contains(rule), "{rule}");
    }
    assert!(!STYLE.contains("url(") && !STYLE.contains("@import") && !STYLE.contains(['\r', '<']));
    let web = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tyr-web")
        .join("static")
        .join("tyr.css");
    let web = std::fs::read_to_string(web).unwrap().to_lowercase();
    for (at, _) in STYLE.match_indices(":#") {
        let hex: String = (STYLE[at + 2..].chars())
            .take_while(char::is_ascii_hexdigit)
            .collect();
        let long: String = hex.chars().flat_map(|c| [c, c]).collect();
        let known = web.contains(&format!("#{hex}")) || (hex.len() == 3 && web.contains(&long));
        assert!(known, "#{hex} is no colour of the web UI");
    }

    let cells = |word: &str| {
        let table = Table::new(["Item"], vec![vec![say(word)]]);
        page(&of(vec![Block::Table(table)], &[]))
    };
    assert!(cells(&"long_name_".repeat(4)).contains("<td class=\"l\">long_name_"));
    assert!(cells(&"a name-".repeat(9)).contains("<td>a name-a name"));

    let quote = |old: &str, new: &str| {
        let quote = super::super::texts::compared(old, new, true);
        let html = page(&of(vec![Block::Quote(quote)], &[]));
        seen(&html);
        let (_, rest) = html.split_once("<blockquote>").unwrap();
        rest.split_once("</blockquote>").unwrap().0.to_string()
    };
    let old = "## A b\r\n\r\n```c\nx;\ny < 1;\n```\n\n| a | b |\n\n- one\n\n";
    let new = "## A c\r\n\r\n```c\nx;\ny < 2;\n```\n\n| a | b |\n\n- one two\n\n";
    assert_eq!(
        quote(old, new),
        concat!(
            "<b>## A <del>b</del> <ins>c</ins></b>\n\n",
            "<pre> x;\n<del>-y &lt; 1;</del>\n<ins>+y &lt; 2;</ins>\n</pre>",
            "\n<code>| a | b |</code>\n\n- one <ins>two</ins>\n"
        )
    );
    assert_eq!(
        quote("A.\r\n\r\n- b\r\n- c\r\n\r\nD.\r\n", "A.\r\n\r\nD.\r\n"),
        "A.\n\n- <del>b</del>\n- <del>c</del>\n\nD.\n"
    );
}

/// <tyr-item id="4697459c-db51-478a-89f4-8119a0014784" type="unittest">
/// A document of sections that are not folded has headings in Markdown, one blank line between
/// its parts, and lines of output in a block that no line of them closes; the page has the same
/// words in their order, such lines with their own signs as text, and of two addresses a link only
/// for the list of tyr's known issues.
/// <tyr-link type="verifies" target="ab94c9f6-adff-429c-bd06-31b46c26a437"></tyr-link>
/// <tyr-link type="verifies" target="5823107c-48c2-4a00-a398-883acb6ff23e"></tyr-link>
/// </tyr-item>
#[test]
fn a_document_links_to_the_known_issues() {
    let lines = [
        (Op::Equal, "  … <b>"),
        (Op::Delete, "-  a"),
        (Op::Insert, "+  \u{1b}b"),
        (Op::Equal, "```"),
    ];
    let lines = lines.map(|(op, l)| (op, l.to_string())).to_vec();
    let known = say("The list: ").status(Inline::KnownIssues);
    let other = Line::default().said("https://example.com/1 | `x");
    let mut r = of(
        vec![
            Block::Para(other),
            section("One", vec![Block::Diff(lines)]),
            section("Two", vec![Block::Para(known)]),
        ],
        &[],
    );
    for b in &mut r.blocks {
        if let Block::Section(s) = b {
            (s.folded, s.count) = (false, Line::default());
        }
    }
    assert_eq!(
        super::super::markdown::document(&r),
        format!(
            concat!(
                "# tyr report: baseline\n\nhttps://example.com/1 | `x\n\n## One\n\n",
                "````diff\n  … <b>\n-  a\n+  {}b\n```\n````\n\n## Two\n\nThe list: {}\n"
            ),
            '\u{1b}', KNOWN_ISSUES
        )
    );
    let html = page(&r);
    let links = seen(&html).links;
    assert_eq!(links, ["#s.one", "#s.two", KNOWN_ISSUES]);
    let pre = "<pre>  … &lt;b&gt;\n<del>-  a</del>\n<ins>+  \u{fffd}b</ins>\n```\n</pre>\n";
    assert!(html.contains(pre), "{html}");
}
