use std::collections::BTreeMap;
use std::path::PathBuf;

use super::super::pieces::Answer::{self, Both, New, Stays};
use super::super::tests::{SEEN, files, id};
use super::super::undo::{self, UndoArgs};
use super::super::{SplitResult, form, run};
use super::*;
use crate::api::Access;
use crate::api::create::{self, CreateArgs, CreateOutput};

const TEXT: &str = "The fan stops. The lamp is lit.";

fn model(name: &str, lists: &str) -> String {
    let types = "{name: key, type: string, unique: true}";
    format!(
        "id: {name}\nexternals:\n{lists}files:\n  - {{name: markdown, tags: hidden}}\n  - {{name: rust}}\nitems:\n  - {{name: need, fields: [{types}]}}\n  - {{name: req, fields: [{types}]}}\n  - {{name: test, fields: [{types}]}}\nlinks:\n  - {{name: refines, from: req, to: [need, req, 'sup:need'], review: true}}\n  - {{name: tested_by, from: req, to: test, direction: down, review: true}}\n  - {{name: relates, from: req, to: need}}\n"
    )
}

/// A product `app` with the needs S-2 to S-7 (S-7 obsolete), the test T-8 and `more`, that uses
/// `sup` with its need S-32; and `users` projects that use the product, each with an item that
/// refines F-1.
struct Family {
    _d: tempfile::TempDir,
    top: PathBuf,
}

impl Family {
    fn new(more: &str, users: usize) -> Family {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let put = |name: &str, lists: &str, text: &str| {
            std::fs::create_dir_all(top.join(name)).unwrap();
            let refined = if name == "app" {
                "'sup:need'"
            } else {
                "'app:req'"
            };
            let model = model(name, lists).replace("'sup:need'", refined);
            std::fs::write(top.join(name).join("tyr-model.yaml"), model).unwrap();
            std::fs::write(top.join(name).join("i.md"), text).unwrap();
        };
        let needs: String = (2..=7)
            .map(|n| match n {
                7 => item(n, "need", "S-7\" obsolete=\"true", "Need 7.", ""),
                n => item(n, "need", &format!("S-{n}"), &format!("Need {n}."), ""),
            })
            .collect();
        let mut lists = "  - {id: sup, path: ../sup}\n".to_string();
        for u in 0..users {
            lists.push_str(&format!("  - {{id: u{u}, path: ../u{u}}}\n"));
        }
        put(
            "app",
            &lists,
            &(needs + &item(8, "test", "T-8", "A test.", "") + more),
        );
        let app = "  - {id: app, path: ../app}\n";
        put("sup", app, &item(32, "need", "S-32", "Far need.", ""));
        for u in 0..users {
            let link = format!(
                "<tyr-link type=\"refines\" project=\"app\" target=\"{}\" reviewed=\"{SEEN}\"/>",
                id(1)
            );
            let text = item(100 + u, "req", &format!("U-{u}"), "Uses it.", &link);
            put(&format!("u{u}"), app, &text);
        }
        Family { _d: d, top }
    }

    fn open(&self) -> Workspace {
        Workspace::open(&self.top.join("app"), Access::ReadWrite).unwrap()
    }

    /// Every file of every project.
    fn all(&self) -> BTreeMap<String, BTreeMap<String, String>> {
        (std::fs::read_dir(&self.top).unwrap())
            .map(|e| e.unwrap().path())
            .map(|p| (p.file_name().unwrap().to_string_lossy().into(), files(&p)))
            .collect()
    }

    /// The fingerprint that a review of item `n` writes now, by its own project.
    fn seen(&self, n: usize) -> String {
        let of = |project: &str| {
            let ws = Workspace::open(&self.top.join(project), Access::ReadOnly).unwrap();
            let i = ws.resolve(&id(n)).ok()?;
            Some(review::fingerprint(&ws.project().model, ws.item(i)))
        };
        of("app").or_else(|| of("sup")).unwrap()
    }
}

fn item(n: usize, kind: &str, key: &str, text: &str, links: &str) -> String {
    let id = id(n);
    let title = key.split('"').next().unwrap();
    format!(
        "<tyr-item id=\"{id}\" type=\"{kind}\" key=\"{key}\">\n\n## Title {title}\n\n{text}\n\n{links}\n</tyr-item>\n\n",
    )
}

fn form_split(ws: &mut Workspace, answers: &[Answer]) -> (form::Form, SplitResult) {
    let mut f = form::Form::new(form::shown(ws, "F-1").unwrap());
    for (k, a) in answers.iter().enumerate() {
        f.give(k, *a);
    }
    f.title = "Light the lamp".into();
    f.fields.insert("key".into(), "F-2".into());
    let r = run(ws, &serde_json::from_value(f.args()).unwrap()).unwrap();
    (f, r)
}

fn like_split(ws: &mut Workspace) -> crate::api::create::like::split::Split {
    let args = CreateArgs {
        like: Some("F-1".into()),
        prose: Some("The lamp is lit.".into()),
        title: Some("Light the lamp".into()),
        fields: vec!["key=F-2".into()],
        ..Default::default()
    };
    let CreateOutput::One(one) = create::run_any(ws, &args).unwrap() else {
        panic!("one item");
    };
    one.like.unwrap().split.unwrap()
}

/// <tyr-item id="b0dc6efc-89aa-4ee2-90fe-eafa8ff285d4" type="unittest">
/// A split takes the review off each of the item's own links that had one: up, down, into
/// another project, into one that is not available, to an obsolete item. One that is suspect,
/// unreviewed or of a type no review looks at stays byte for byte, as do the other attributes,
/// the line ends and the lines of each link, the links of every other item, and every other
/// project. So it is for the UIs' split and for a piece taken out by `create`; the form says
/// the number before, and undoing it gives every byte back.
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// <tyr-link type="verifies" target="c23a9898-2d24-4eab-aff8-12c08f303faf"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_takes_the_reviews_off_the_own_links() {
    let bare = Family::new("", 0);
    let seen = |n: usize| bare.seen(n);
    let link = |n: usize, rest: &str| format!("target=\"{}\"{rest}/>", id(n));
    // Each as it is before and after.
    let lost = |a: String, b: String, print: String| {
        (format!("{a} reviewed=\"{print}\"{b}"), format!("{a}{b}"))
    };
    let kept = |l: String| (l.clone(), l);
    let gone = id(77);
    let links = [
        lost(
            format!("<tyr-link type=\"refines\" target=\"{}\"", id(2)),
            " by='me'/>".into(),
            seen(2),
        ),
        (
            format!(
                "<tyr-link\n  reviewed='{}'\n  type=\"refines\" {}",
                seen(3),
                link(3, "")
            ),
            format!("<tyr-link\n  type=\"refines\" {}", link(3, "")),
        ),
        // On a line of its own, which goes.
        (
            format!(
                "<tyr-link type=\"tested_by\"\n  target=\"{}\"\n  reviewed=\"{}\"\n/>",
                id(8),
                seen(8)
            ),
            format!("<tyr-link type=\"tested_by\"\n  target=\"{}\"\n/>", id(8)),
        ),
        lost(
            format!(
                "<tyr-link type=\"refines\" project=\"sup\" target=\"{}\"",
                id(32)
            ),
            "/>".into(),
            seen(32),
        ),
        lost(
            format!("<tyr-link type=\"refines\" target=\"{}\"", id(7)),
            "/>".into(),
            seen(7),
        ),
        lost(
            format!("<tyr-link type=\"refines\" project=\"far\" target=\"{gone}\""),
            "/>".into(),
            SEEN.into(),
        ),
        kept(format!(
            "<tyr-link type=\"refines\"  {}",
            link(4, &format!("  reviewed='{SEEN}' "))
        )),
        kept(format!("<tyr-link type=\"refines\" {}", link(5, " "))),
        kept(format!(
            "<tyr-link type=\"relates\" {}",
            link(6, &format!(" reviewed=\"{}\"", seen(6)))
        )),
    ];
    let f1 = |text: &str, k: usize| {
        let all = links.iter().map(|l| if k == 0 { &l.0 } else { &l.1 });
        let all: Vec<&str> = all.map(String::as_str).collect();
        item(1, "req", "F-1", text, &all.join("\n"))
    };
    // Another item with a reviewed link to the same need, and one to F-1.
    let by = format!(
        "<tyr-link type=\"refines\" target=\"{}\" reviewed=\"{}\"/>\n<tyr-link type=\"refines\" target=\"{}\" reviewed=\"{SEEN}\"/>",
        id(2),
        seen(2),
        id(1)
    );
    let other = item(9, "req", "F-9", "Other.", &by);
    for crlf in [false, true] {
        let nl = |t: String| match crlf {
            true => t.replace('\n', "\r\n"),
            false => t,
        };
        let far = "  - {id: far, path: ../far}\n";
        let family = || {
            let f = Family::new("", 1);
            let app = f.top.join("app");
            let m = std::fs::read_to_string(app.join("tyr-model.yaml")).unwrap();
            let m = m.replacen("files:", &format!("{far}files:"), 1);
            std::fs::write(
                app.join("tyr-model.yaml"),
                m.replace("'sup:need'", "'sup:need', 'far:need'"),
            )
            .unwrap();
            std::fs::write(app.join("f.md"), nl(f1(TEXT, 0) + &other)).unwrap();
            f
        };
        let after = |f: &Family, was: &BTreeMap<String, BTreeMap<String, String>>| {
            let mut now = f.all();
            let file = now.get_mut("app").unwrap().remove("f.md").unwrap();
            assert!(file.starts_with(&nl(f1("The fan stops.", 1))), "{file}");
            assert!(file.ends_with(&nl(other.clone())), "{file}");
            assert_eq!(file.matches("reviewed=").count(), 4, "{file}");
            let mut was = was.clone();
            was.get_mut("app").unwrap().remove("f.md");
            assert_eq!(now, was);
        };

        let f = family();
        let (was, mut ws) = (f.all(), f.open());
        let (form, r) = form_split(&mut ws, &[Stays, New]);
        after(&f, &was);
        // Two to F-1; from it the four that lost it, the suspect one and the one never reviewed;
        // and the five needs that F-2 refines.
        assert_eq!((form.to_review(), r.to_review), (2 + 6 + 5, 2 + 6 + 5));
        let undo = r.undo.unwrap();
        undo::run(&mut ws, &UndoArgs { undo }).unwrap();
        assert_eq!(f.all(), was);

        let f = family();
        let split = like_split(&mut f.open());
        after(&f, &was);
        assert_eq!((split.to_review, split.own_to_review), (2, 6));
        let hint = "one that no longer fits: `tyr unlink F-1 refines S-2`";
        assert_eq!(split.own_hint.as_deref(), Some(hint));
        assert_eq!(split.lacks, ["F-2 has no tested_by link; F-1 has 1"]);
    }
}

/// <tyr-item id="2a7e3f93-6e73-48fc-892f-2770cf2ed7f2" type="unittest">
/// A split after which the item reads as it did, each sentence given to both, takes no review
/// off its own links, which stay byte for byte, and the form counts none of them.
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// </tyr-item>
#[test]
fn a_split_that_leaves_the_text_leaves_the_reviews() {
    let link = |n: usize, print: &str| {
        let id = id(n);
        format!("<tyr-link type=\"refines\" target=\"{id}\" reviewed=\"{print}\"/>")
    };
    let seen = Family::new("", 0).seen(2);
    let f1 = item(
        1,
        "req",
        "F-1",
        TEXT,
        &format!("{}\n{}", link(2, &seen), link(3, SEEN)),
    );
    for (answers, taken) in [([Both, Both], 0), ([Both, New], 1)] {
        let f = Family::new(&f1, 0);
        let mut ws = f.open();
        let (form, r) = form_split(&mut ws, &answers);
        // Two of F-2, and of F-1 the suspect one.
        assert_eq!(r.to_review, 3 + taken);
        assert_eq!(form.to_review(), r.to_review);
        let now = std::fs::read_to_string(f.top.join("app/i.md")).unwrap();
        assert_eq!(now.contains(&f1), taken == 0, "{now}");
        assert_eq!(now.matches(&seen).count(), 1 - taken, "{now}");
        assert_eq!(now.matches(SEEN).count(), 1);
    }
    // A link to itself is one link, and suspect by the split alone.
    let f1 = item(1, "req", "F-1", TEXT, &link(1, SEEN));
    let f = Family::new(&f1, 0);
    let print = f.seen(1);
    let path = f.top.join("app/i.md");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(&path, text.replace(SEEN, &print)).unwrap();
    let (form, r) = form_split(&mut f.open(), &[Stays, New]);
    assert_eq!((form.to_review(), r.to_review), (1, 1));
}

/// <tyr-item id="039a18d0-6177-4bd7-8393-4ab38ce6de8f" type="unittest">
/// The work of a split for the item's own links, and for counting those to review, grows with
/// the links of the item, not with the projects that use the product times their items.
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// </tyr-item>
#[test]
fn the_own_links_cost_no_more_with_many_projects() {
    let of = |links: usize, users: usize| {
        let seen = Family::new("", 0).seen(2);
        let one = format!(
            "<tyr-link type=\"refines\" target=\"{}\" reviewed=\"{seen}\"/>\n",
            id(2)
        );
        let f = Family::new(&item(1, "req", "F-1", TEXT, &one.repeat(links)), users);
        let ws = f.open();
        (f, ws)
    };
    let work = |(_, ws): &(Family, Workspace)| {
        let i = ws.resolve("F-1").unwrap();
        let own = Own::before(ws, i);
        assert!(own.gone(ws, i).is_none());
        assert_eq!(to_review(ws, i).0, 0);
        assert!(lacks(ws, i, i).is_empty());
        counted(ws, i);
    };
    let (few, many) = (of(20, 2), of(320, 2));
    let g = crate::growth::growth(20, || work(&few), || work(&many));
    assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    // Sixteen times the projects: the same links, looked at once.
    let more = of(20, 32);
    let steps = |x| crate::growth::steps(|| work(x)).1;
    assert_eq!(steps(&few), steps(&more));
    let g = crate::growth::growth(20, || work(&few), || work(&more));
    assert!(g.ratio() < 16.0, "{g}");
}

/// <tyr-item id="59377feb-4f04-4d54-aea3-6cbd1d9ce8fa" type="unittest">
/// In a source comment the review goes with its place in the tag: the line that held only it
/// too, the comment's marks, the other links and the code staying.
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// </tyr-item>
#[test]
fn in_a_source_comment() {
    let seen = Family::new("", 0).seen(2);
    let (a, b) = (id(1), id(2));
    let source = |mark: &str, text: &str, end: &str| {
        let tag = format!("<tyr-link type=\"refines\"\n///   target=\"{b}\"{mark}{end}");
        format!(
            "/// <tyr-item id=\"{a}\" type=\"req\" key=\"F-1\">\n/// # Fan\n///\n/// {text}\n/// {tag}\n/// <tyr-link type=\"relates\" target=\"{b}\"></tyr-link>\n/// </tyr-item>\nfn fan() {{}}\n"
        )
    };
    let f = Family::new("", 0);
    let path = f.top.join("app/f.rs");
    let mark = format!("\n///   reviewed=\"{seen}\"");
    std::fs::write(&path, source(&mark, TEXT, "></tyr-link>")).unwrap();
    let args = CreateArgs {
        like: Some("F-1".into()),
        prose: Some("The lamp is lit.".into()),
        title: Some("Light the lamp".into()),
        fields: vec!["key=F-2".into()],
        file: Some("i.md".into()),
        ..Default::default()
    };
    create::run_any(&mut f.open(), &args).unwrap();
    let now = std::fs::read_to_string(&path).unwrap();
    assert_eq!(now, source("", "The fan stops.", "></tyr-link>"));
}
