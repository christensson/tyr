use std::path::Path;

use super::*;
use crate::api::coverage::{CoverageArgs, Doubts, run};
use crate::api::{Access, Workspace};
use crate::diagnostic::Code;

const ID: &str = "0000-4000-8000-000000000001";

fn write(top: &Path, p: &str, bytes: impl AsRef<[u8]>) {
    let p = top.join(p);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(p, bytes).unwrap();
}

fn open(dir: &Path) -> Workspace {
    Workspace::open(dir, Access::ReadOnly).unwrap()
}

fn places_of(ws: &Workspace) -> Vec<(Option<String>, usize)> {
    (of(&ws.snapshot().world()).into_iter())
        .map(|n| (n.project, n.places))
        .collect()
}

/// The `items-not-read` warnings of the check.
fn told(ws: &Workspace) -> Vec<String> {
    (crate::check::check(&ws.snapshot().world()).into_iter())
        .filter(|d| d.code == Code::ItemsNotRead)
        .map(|d| d.message)
        .collect()
}

const FILES: &str = "files:\n  - {name: markdown, tags: hidden}\n";

/// <tyr-item id="0d6a1f53-6f0e-4b1c-9f6e-2a7f43d2c1a5" type="unittest">
/// Each way an item may stand somewhere and be in no count is a place, once a line, also where
/// two findings name it, and coverage is then not complete, whatever paths are asked for; a file
/// without a tag, a second item with one id, a wrong field and a broken link are none, and
/// nothing is said.
/// <tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"></tyr-link>
/// </tyr-item>
#[test]
fn what_hides_an_item_is_a_place() {
    let item = |n: &str, more: &str| {
        format!("<tyr-item id=\"{n}{n}{n}{n}{n}{n}{n}{n}-{ID}\" {more}>\nText {n}.\n</tyr-item>\n")
    };
    let latin = |s: String| [s.as_bytes(), b"20 \xb0C\n"].concat();
    for (what, bytes, n) in [
        ("sound", item("b", "type=\"req\"").into_bytes(), 0),
        ("latin-1", latin(item("b", "type=\"req\"")), 1),
        ("latin-1 without a tag", latin("Text\n".into()), 0),
        (
            "a misspelt tag",
            item("b", "type=\"req\"")
                .replace("tyr-item", "tyr-itme")
                .into(),
            1,
        ),
        (
            "no closing tag",
            item("b", "type=\"req\"").replace("</tyr-item>", "").into(),
            1,
        ),
        (
            "old Mac line ends",
            item("b", "type=\"req\"").replace('\n', "\r").into(),
            1,
        ),
        // Told by the check, as what may be an example.
        (
            "an item in a code block",
            format!(
                "```xml\n{}",
                item("b", "type=\"req\"").replace(">\nText", ">\n```\nText")
            )
            .into(),
            0,
        ),
        ("a broken quote", item("b", "type=\"req").into_bytes(), 1),
        ("no type", item("b", "").into_bytes(), 1),
        (
            "two of an unknown type",
            (item("b", "type=\"rek\"") + &item("c", "type=\"rek\"")).into(),
            2,
        ),
        (
            "the same id twice, a field and a link that are wrong",
            (item("a", "type=\"req\" size=\"1\"").replace(
                "Text a.",
                &format!("<tyr-link type=\"meets\" target=\"ffffffff-{ID}\"/>"),
            ))
            .into(),
            0,
        ),
    ] {
        let d = tempfile::tempdir().unwrap();
        write(
            d.path(),
            "tyr-model.yaml",
            format!(
                "{FILES}items:\n  - name: req\nlinks:\n  - {{name: meets, from: req, to: req, require_outgoing: true}}\n"
            ),
        );
        let link = format!("<tyr-link type=\"meets\" target=\"aaaaaaaa-{ID}\"/>\n</tyr-item>");
        write(
            d.path(),
            "a.md",
            item("a", "type=\"req\"").replace("</tyr-item>", &link),
        );
        write(d.path(), "b.md", bytes);
        let ws = open(d.path());
        let want: Vec<_> = (n > 0).then_some((None, n)).into_iter().collect();
        assert_eq!(places_of(&ws), want, "{what}");
        let args = CoverageArgs {
            paths: vec!["a.md".into()],
            ..Default::default()
        };
        let r = run(&ws, &args).unwrap();
        assert_eq!((r.rules[0].covered, r.rules[0].total), (1, 1), "{what}");
        assert_eq!(r.complete(), n == 0, "{what}");
        let said = serde_json::to_value(&r).unwrap();
        assert_eq!(said.get("doubts").is_some(), n > 0, "{what}");
        // What a browser reads of it is what stands there.
        assert_eq!(Doubts::read(&said["doubts"]), r.doubts, "{what}");
        assert!(told(&ws).is_empty(), "its own check names each: {what}");
    }
}

/// <tyr-item id="5b0f7f2e-93c4-4d0b-8a5e-71c6b9b2d3f8" type="unittest">
/// A product that lists 20 projects using it hears nothing of their broken files and looks at
/// none of their items, also when their links cover its needs; each of them, whose link leads
/// into the product, is told once of the product's broken files, whatever their number, and so is
/// one whose rule alone names the product; a product is told of them where an exception of its rules
/// follows links into them. One that only lists it is not, nor one whose only
/// link stands in an obsolete item.
/// <tyr-link type="verifies" target="689d930b-f8b9-447d-a8f9-222d4b887329"></tyr-link>
/// </tyr-item>
#[test]
fn only_what_a_project_rests_on_is_told() {
    let d = tempfile::tempdir().unwrap();
    let top = d.path();
    let need = |id: &str| format!("<tyr-item id=\"{id}-{ID}\" type=\"need\">\nN\n</tyr-item>\n");
    let broken = |text: String| [text.as_bytes(), b"\xb0\n"].concat();
    let link = "links:\n  - {name: meets, from: req, to: need, require_incoming: true}\n";
    let mut listed = String::new();
    let using = |rule: &str| {
        format!(
            "id: ID\nexternals:\n  - {{id: p, path: ../p}}\n{FILES}items:\n  - name: req\nlinks:\n{rule}"
        )
    };
    let to_need = "  - {name: meets, from: req, to: 'p:need'}\n";
    let any = "  - {name: meets, from: req}\n";
    for i in 0..20 {
        listed += &format!("  - {{id: u{i}, path: ../u{i}}}\n");
        write(
            top,
            &format!("u{i}/tyr-model.yaml"),
            using(any).replace("ID", &format!("u{i}")),
        );
        write(
            top,
            &format!("u{i}/r.md"),
            format!(
                "<tyr-item id=\"{:08x}-{ID}\" type=\"req\">\nR\n<tyr-link type=\"meets\" project=\"p\" target=\"aaaaaaaa-{ID}\"/>\n</tyr-item>\n",
                i + 1
            ),
        );
        write(top, &format!("u{i}/broken.md"), broken(need("cccccccc")));
    }
    write(
        top,
        "p/tyr-model.yaml",
        format!("id: p\nexternals:\n{listed}{FILES}items:\n  - name: need\n  - name: req\n{link}"),
    );
    write(top, "p/n.md", need("aaaaaaaa"));
    let p = open(&top.join("p"));
    let (none, steps) = crate::growth::steps(|| of(&p.snapshot().world()));
    assert!(none.is_empty(), "{none:?}");
    assert_eq!(steps, 1, "the product's own item, none of theirs");
    assert!(told(&p).is_empty());

    // Now the product's files are broken, two of them, and one of a wrong type.
    write(top, "p/b1.md", broken(need("bbbbbbbb")));
    write(top, "p/b2.md", broken(need("dddddddd")));
    write(top, "p/b3.md", need("eeeeeeee").replace("need", "ned"));
    let u = open(&top.join("u0"));
    let says = "3 places of p could not be read, so items of it may be missing here; \
                `tyr --project p check` names what is wrong";
    assert_eq!(told(&u), [says]);
    let all = places_of(&u);
    assert_eq!(all, [(None, 1), (Some("p".to_string()), 3)]);

    let req = format!("<tyr-item id=\"ffffffff-{ID}\" type=\"req\">\nR\n</tyr-item>\n");
    write(top, "r/tyr-model.yaml", using(to_need).replace("ID", "r"));
    write(top, "r/r.md", &req);
    assert_eq!(told(&open(&top.join("r"))), [says], "a rule names it");
    write(top, "l/tyr-model.yaml", using(any).replace("ID", "l"));
    write(top, "l/r.md", &req);
    assert!(told(&open(&top.join("l"))).is_empty(), "only listed");
    let old = std::fs::read_to_string(top.join("u1/r.md")).unwrap();
    write(
        top,
        "l/r.md",
        old.replace("type=\"req\"", "type=\"req\" obsolete=\"true\""),
    );
    assert!(told(&open(&top.join("l"))).is_empty(), "an obsolete link");

    // An exception that follows links: one not read there may be what excuses or needs an item.
    let model = |rule: &str| {
        format!(
            "id: q\nexternals:\n  - {{id: u0, path: ../u0}}\n{FILES}items:\n  - name: need\n  - name: req\nlinks:\n  - name: meets\n    from: req\n    to: need\n    require_incoming:\n      except: [{{items: '{rule}', reason: None asks for it.}}]\n"
        )
    };
    write(top, "q/n.md", need("aaaaaaaa"));
    for (rule, rows) in [("!linked_from(\"meets\")", 1), ("id == \"x\"", 0)] {
        write(top, "q/tyr-model.yaml", model(rule));
        let q = open(&top.join("q"));
        assert_eq!(places_of(&q).len(), rows, "{rule}");
        assert_eq!(told(&q).len(), rows, "{rule}");
    }
}
