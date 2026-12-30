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
    // Of a type that nothing asks about later.
    for k in 0..f.links.len() {
        if f.said(k).is_none() && !f.shown.links[k].link.review {
            f.links[k] = Some(Both);
        }
    }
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
        reviews(ws, i);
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

fn own(kind: &str, project: &str, n: usize, print: &str) -> String {
    let project = match project {
        "" => String::new(),
        p => format!(" project=\"{p}\""),
    };
    let print = match print {
        "" => String::new(),
        p => format!(" reviewed=\"{p}\""),
    };
    let id = id(n);
    format!("<tyr-link type=\"{kind}\"{project} target=\"{id}\"{print}/>")
}

fn asked(ws: &Workspace) -> form::Form {
    let mut f = form::Form::new(form::shown(ws, "F-1").unwrap());
    f.give(1, New);
    f.title = "Light the lamp".into();
    f.fields.insert("key".into(), "F-2".into());
    f
}

fn write(ws: &mut Workspace, f: &form::Form) -> crate::Result<SplitResult> {
    run(ws, &serde_json::from_value(f.args()).unwrap())
}

/// The own links of an item as `LINKTYPE → ITEM`, with a `*` where one has a review.
fn has(ws: &Workspace, item: &str) -> Vec<String> {
    let i = ws.resolve(item).unwrap();
    let w = ws.snapshot().world();
    (ws.item(i).links.iter().zip(like::targets(&w, i)))
        .map(|(l, to)| {
            let seen = if l.reviewed.is_some() { "*" } else { "" };
            format!("{} → {}{seen}", l.link_type, ws.name_across(to.unwrap()))
        })
        .collect()
}

/// The rows of the form as `LINKTYPE → ITEM`.
fn rows(f: &form::Form) -> Vec<String> {
    (f.shown.links.iter())
        .map(|l| format!("{} → {}", l.link.link_type, l.link.from.full_name()))
        .collect()
}

/// <tyr-item id="6a00bbb4-78b0-41d8-8dd9-2898a87eaaf2" type="unittest">
/// Of an item with several links of its own, up, down and into another project, each part gets
/// exactly those it was said to keep, in every mix of the three answers, and none counts as
/// reviewed: not one that stays, went, or is at both. One upstream that nobody answered is at
/// both, one downstream stays, one to an obsolete item is not asked about and stays, and one of a
/// type that is not reviewed holds the split up, in the form and in the write. The form says the
/// number of reviews before, the answer what became of them, and undoing it gives every byte
/// back.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// <tyr-link type="verifies" target="d0b3ff00-c7c1-432a-b813-518bc46a605e"></tyr-link>
/// </tyr-item>
#[test]
fn each_part_keeps_the_links_it_was_given() {
    let bare = Family::new("", 0);
    let links = [
        own("refines", "", 2, &bare.seen(2)),
        own("refines", "", 3, SEEN),
        own("refines", "sup", 32, &bare.seen(32)),
        own("relates", "", 4, ""),
        // Written twice: one link.
        own("refines", "", 2, ""),
        own("tested_by", "", 8, &bare.seen(8)),
        own("refines", "", 7, SEEN),
    ];
    let f = Family::new(&item(1, "req", "F-1", TEXT, &links.join("\n")), 0);
    let was = f.all();
    let words = [
        "refines → S-2",
        "refines → S-3",
        "refines → sup:S-32",
        "relates → S-4",
        "tested_by → T-8",
    ];
    let answers = [None, Some(Stays), Some(New), Some(Both)];
    for n in 0..64 {
        let mut ws = f.open();
        let mut form = asked(&ws);
        assert_eq!(rows(&form), words);
        assert!(form.links.iter().all(Option::is_none));
        if n % 9 == 0 {
            // The text stays: so do the reviews of the links that do.
            form.give(1, Both);
        }
        form.links = (0..5)
            .map(|k| answers[(n + n / 4 * k + k * k) % 4])
            .collect();
        if form.links[3].is_none() {
            let why = form.waits(&[]).unwrap();
            assert_eq!(
                why,
                "Say which part 1 link is about: nothing will ask later"
            );
            let e = write(&mut ws, &form).unwrap_err();
            assert!(
                e.message.starts_with("say which part keeps relates → S-4"),
                "{e}"
            );
            assert_eq!(f.all(), was);
            form.links[3] = Some(Both);
        }
        assert_eq!(form.waits(&[]), None);
        let r = write(&mut ws, &form).unwrap();
        assert_eq!(r.to_review, form.to_review(), "{n}: {:?}", form.links);
        let means = |k: usize| form.links[k].unwrap_or(if k == 4 { Stays } else { Both });
        let of = |takes: fn(Answer) -> bool| -> Vec<&str> {
            (0..5)
                .filter(|k| takes(means(*k)))
                .map(|k| words[k])
                .collect()
        };
        let (mut old, mut new) = (has(&ws, "F-1"), has(&ws, "F-2"));
        assert!(new.iter().all(|l| !l.ends_with('*')), "{new:?}");
        new.sort();
        let mut due = of(Answer::goes);
        due.sort();
        assert_eq!(new, due, "{n}");
        if n % 9 != 0 {
            let reviewed: Vec<_> = old.iter().filter(|l| l.ends_with('*')).collect();
            // Those that were suspect, and are.
            let suspect = ["refines → S-3*", "refines → S-7*"];
            assert!(
                reviewed.iter().all(|l| suspect.contains(&l.as_str())),
                "{old:?}"
            );
        }
        old.iter_mut().for_each(|l| *l = l.replace('*', ""));
        let at = old.iter().position(|l| l == "refines → S-7");
        old.remove(at.expect("the one to an obsolete item stays"));
        old.sort();
        old.dedup();
        let mut due = of(Answer::stays);
        due.sort();
        assert_eq!(old, due, "{n}");
        let counts = [Stays, New, Both].map(|a| (0..5).filter(|k| means(*k) == a).count());
        assert_eq!(r.own, counts);
        assert!(r.said.contains(" Its own: "), "{}", r.said);
        undo::run(
            &mut ws,
            &UndoArgs {
                undo: r.undo.unwrap(),
            },
        )
        .unwrap();
        assert_eq!(f.all(), was);
    }
}

/// <tyr-item id="f989e52f-d678-4d63-903d-d5fc10372449" type="unittest">
/// With a single link upstream nothing is asked, also where another leads to an obsolete item or
/// to none: both parts have it, each to be reviewed, and the split waits for no answer, of a type
/// that is not reviewed either. A link to a test alone is asked about, and where nobody answers
/// it stays.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// </tyr-item>
#[test]
fn a_single_link_upstream_is_not_asked_about() {
    for (links, asks, new) in [
        (
            [own("refines", "", 2, SEEN), own("refines", "", 7, "")],
            vec![],
            "refines → S-2",
        ),
        (
            [own("relates", "", 4, ""), own("refines", "", 77, "")],
            vec![],
            "relates → S-4",
        ),
        (
            [own("refines", "", 2, SEEN), own("tested_by", "", 8, SEEN)],
            vec!["tested_by → T-8"],
            "refines → S-2",
        ),
    ] {
        let f = Family::new(&item(1, "req", "F-1", TEXT, &links.join("\n")), 0);
        let mut ws = f.open();
        let form = asked(&ws);
        assert_eq!(rows(&form), asks);
        assert_eq!(form.waits(&[]), None);
        assert_eq!(form.takes_like().links.len(), 1);
        let r = write(&mut ws, &form).unwrap();
        assert_eq!(r.to_review, form.to_review());
        assert_eq!(has(&ws, "F-2"), [new]);
        assert_eq!(ws.item(ws.resolve("F-1").unwrap()).links.len(), 2);
    }
}

/// <tyr-item id="d2e5a93f-8b05-4103-8047-7f65e1cec6c5" type="unittest">
/// Two items of the same id and key in two projects are two links: what is said of one never
/// lands on the other.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// </tyr-item>
#[test]
fn items_that_share_an_id_are_told_apart() {
    let links = [own("refines", "", 2, ""), own("refines", "sup", 2, "")];
    for (a, b) in [(Stays, New), (New, Stays), (Both, New)] {
        let f = Family::new(&item(1, "req", "F-1", TEXT, &links.join("\n")), 0);
        let there = f.top.join("sup/i.md");
        std::fs::write(&there, item(2, "need", "S-2", "Far need.", "")).unwrap();
        let mut ws = f.open();
        let mut form = asked(&ws);
        assert_eq!(rows(&form), ["refines → S-2", "refines → sup:S-2"]);
        form.links = vec![Some(a), Some(b)];
        write(&mut ws, &form).unwrap();
        let due = |takes: fn(Answer) -> bool| -> Vec<&str> {
            [(a, "refines → S-2"), (b, "refines → sup:S-2")]
                .into_iter()
                .filter(|(a, _)| takes(*a))
                .map(|x| x.1)
                .collect()
        };
        assert_eq!(has(&ws, "F-1"), due(Answer::stays));
        assert_eq!(has(&ws, "F-2"), due(Answer::goes));
    }
}

/// <tyr-item id="f0c7c4df-c42c-4f65-906c-3e721cc6f9c8" type="unittest">
/// A link upstream that nobody answered, since both have it, is said too when it comes or goes
/// under the open form: its item made obsolete, or gone; brought back; also where it is the only
/// one, that is not asked about. The split waits until that was read. A change elsewhere says
/// nothing.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
/// </tyr-item>
#[test]
fn no_link_joins_or_leaves_unsaid() {
    let refines = |all: &[usize]| -> String {
        let of = |n: &usize| own("refines", if *n == 32 { "sup" } else { "" }, *n, "");
        all.iter().map(of).collect::<Vec<_>>().join("\n")
    };
    let old = "key=\"S-3\" obsolete=\"true\"";
    for (links, project, from, to, went, came) in [
        (
            &[2, 3, 32][..],
            "app",
            "key=\"S-3\"",
            old,
            "refines → S-3 (obsolete) stays at F-1",
            "F-1 has refines → S-3 now too",
        ),
        (
            &[3],
            "app",
            "key=\"S-3\"",
            old,
            "refines → S-3 (obsolete) stays at F-1",
            "F-1 has refines → S-3 now too",
        ),
        (
            &[2, 3, 32],
            "sup",
            "",
            "",
            "refines → sup:S-32 stays at F-1: its item is not found",
            "F-1 has refines → sup:S-32 now too",
        ),
    ] {
        let f = Family::new(&item(1, "req", "F-1", TEXT, &refines(links)), 0);
        let mut ws = f.open();
        let path = f.top.join(project).join("i.md");
        let was = std::fs::read_to_string(&path).unwrap();
        let mut form = asked(&ws);
        form.links.fill(None);
        let mut follow = |form: &mut form::Form, text: &str| {
            std::fs::write(&path, text).unwrap();
            ws.refresh().unwrap();
            form.follow(form::shown(&ws, "F-1").unwrap());
            let said = std::mem::take(&mut form.changed);
            if !said.is_empty() {
                form.changed.clone_from(&said);
                assert_eq!(form.waits(&[]).unwrap(), "Read what changed on disk first");
                form.go_on();
            }
            said
        };
        let now = if from.is_empty() {
            String::new()
        } else {
            was.replacen(from, to, 1)
        };
        assert_ne!(was, now);
        assert_eq!(follow(&mut form, &now), [went], "{links:?}");
        assert_eq!(follow(&mut form, &was), [came], "{links:?}");
        assert_eq!(follow(&mut form, &(was.clone() + "\nMore.\n")), [""; 0]);
    }
}

/// <tyr-item id="f673a3a4-aca3-450b-9aab-12845f8fd984" type="unittest">
/// The item's own links that are others by now, or lead to an item that changed, went obsolete or
/// is gone, also one of another project: a split on the old state is refused with nothing
/// written. The form that follows keeps the answers of the others at their links, asks again for
/// one whose item changed, says what became of one that is not asked about any more, and waits
/// until that was read.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// <tyr-link type="verifies" target="85d868e4-93d2-481c-ad4f-93067fc782da"></tyr-link>
/// </tyr-item>
#[test]
fn an_answer_stays_with_its_link() {
    let refines = |all: &[usize]| -> String {
        let of = |n: &usize| own("refines", if *n == 32 { "sup" } else { "" }, *n, "");
        all.iter().map(of).collect::<Vec<_>>().join("\n")
    };
    let f1 = |all: &[usize]| item(1, "req", "F-1", TEXT, &refines(all));
    let was = f1(&[2, 3, 32]);
    // What changes, the answers then, and what is said.
    type Case = (
        &'static str,
        Box<dyn Fn(&str) -> String>,
        Vec<(&'static str, Option<Answer>)>,
        &'static str,
    );
    let to = |all: &'static [usize]| -> Box<dyn Fn(&str) -> String> {
        let (was, now) = (was.clone(), f1(all));
        Box::new(move |t| t.replace(&was, &now))
    };
    let cases: Vec<Case> = vec![
        (
            "app",
            to(&[5, 32, 3]),
            vec![
                ("refines → S-5", None),
                ("refines → sup:S-32", Some(Stays)),
                ("refines → S-3", Some(New)),
            ],
            "F-1 has refines → S-5 now too\nF-1 no longer has refines → S-2",
        ),
        (
            "app",
            to(&[3]),
            vec![],
            "refines → S-3 is the only one left: both have it\nF-1 no longer has refines → S-2\nF-1 no longer has refines → sup:S-32",
        ),
        (
            "app",
            Box::new(|t| t.replace("Need 3.", "Need three.")),
            vec![
                ("refines → S-2", Some(New)),
                ("refines → S-3", None),
                ("refines → sup:S-32", Some(Stays)),
            ],
            "S-3 changed: say again which part it is about",
        ),
        (
            "app",
            Box::new(|t| t.replace("key=\"S-3\"", "key=\"S-3\" obsolete=\"true\"")),
            vec![
                ("refines → S-2", Some(New)),
                ("refines → sup:S-32", Some(Stays)),
            ],
            "refines → S-3 (obsolete) stays at F-1",
        ),
        (
            "sup",
            Box::new(|t| t.replace("Far need.", "Farther.")),
            vec![
                ("refines → S-2", Some(New)),
                ("refines → S-3", Some(New)),
                ("refines → sup:S-32", None),
            ],
            "sup:S-32 changed: say again which part it is about",
        ),
        (
            "sup",
            Box::new(|_| String::new()),
            vec![("refines → S-2", Some(New)), ("refines → S-3", Some(New))],
            "refines → sup:S-32 stays at F-1: its item is not found",
        ),
    ];
    for (project, change, due, said) in cases {
        let f = Family::new(&was, 0);
        let mut ws = f.open();
        let mut form = asked(&ws);
        form.links = vec![Some(New), Some(New), Some(Stays)];
        let same = form.clone();
        form.follow(form::shown(&ws, "F-1").unwrap());
        assert_eq!(form, same);
        let path = f.top.join(project).join("i.md");
        let text = change(&std::fs::read_to_string(&path).unwrap());
        std::fs::write(&path, text).unwrap();
        let now = f.all();
        let e = write(&mut ws, &form).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::Conflict, "{said}: {e}");
        assert_eq!(f.all(), now);
        ws.refresh().unwrap();
        form.follow(form::shown(&ws, "F-1").unwrap());
        let rows = rows(&form);
        let is: Vec<_> = (rows.iter().map(String::as_str))
            .zip(form.links.clone())
            .collect();
        assert_eq!(is, due, "{said}");
        let all = form.changed.join("\n");
        assert!(all.contains(said), "{said}: {all}");
        assert_eq!(form.waits(&[]).unwrap(), "Read what changed on disk first");
        form.go_on();
        let r = write(&mut ws, &form).unwrap();
        assert_eq!(r.to_review, form.to_review());
    }
}

/// <tyr-item id="64b1bfe9-d123-48e6-b226-03fa883ccc97" type="unittest">
/// With one item for each piece all have the links upstream, each to be reviewed, and nobody is
/// asked; an answer given before is there again after it. One of a type that is not reviewed, and
/// one to a test, are asked about for each part, and lead from exactly those that were said.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// <tyr-link type="verifies" target="9643fae3-dcd9-4253-a2fe-6dc9b86a5547"></tyr-link>
/// </tyr-item>
#[test]
fn one_item_per_piece_and_the_own_links() {
    let links = [
        own("refines", "", 2, SEEN),
        own("refines", "", 3, SEEN),
        own("relates", "", 4, ""),
        own("tested_by", "", 8, SEEN),
    ];
    let text = "The fan stops. The lamp is lit. The horn sounds.";
    let f = Family::new(&item(1, "req", "F-1", text, &links.join("\n")), 0);
    let mut ws = f.open();
    let mut form = asked(&ws);
    form.give(2, New);
    form.links = vec![Some(New), None, Some(New), Some(New)];
    form.set_each(true);
    let asks: Vec<usize> = (0..4).filter(|k| form.asks(*k)).collect();
    assert_eq!(asks, [2, 3]);
    assert_eq!(form.links, [Some(New), None, None, None]);
    assert_eq!((form.said(0), form.said(2)), (Some(Both), None));
    form.set_each(false);
    assert_eq!(form.said(0), Some(New));
    form.set_each(true);
    form.set_title_of(1, "Light".into());
    form.set_title_of(2, "Sound".into());
    assert!(form.waits(&[]).unwrap().contains("nothing will ask later"));
    write(&mut ws, &form).unwrap_err();
    form.about(2, Some(2), true);
    form.about(3, None, true);
    form.about(3, Some(1), true);
    assert_eq!(form.waits(&[]), None);
    assert_eq!(
        form.lacks(),
        [
            "F-1 would have no relates link",
            "New item 1 would have no relates link",
            "New item 2 would have no tested_by link"
        ]
    );
    let r = write(&mut ws, &form).unwrap();
    assert_eq!(r.to_review, form.to_review());
    assert_eq!(r.new_names(), ["F-2", "F-3"]);
    let bare = |item: &str| -> Vec<String> {
        let mut all = has(&ws, item);
        all.iter_mut().for_each(|l| *l = l.replace('*', ""));
        all
    };
    let (up, down) = (["refines → S-2", "refines → S-3"], "tested_by → T-8");
    assert_eq!(bare("F-1"), [up[0], up[1], down]);
    assert_eq!(has(&ws, "F-2"), [up[0], up[1], down]);
    assert_eq!(has(&ws, "F-3"), [up[0], up[1], "relates → S-4"]);
}

/// <tyr-item id="41312c42-7745-45a0-9d27-0d8b66da8893" type="unittest">
/// A form kept by a tyr that did not ask about the item's own links loads with everything typed
/// and answered. Until it has followed the item nothing is written with it, and then the links are
/// asked about, without a word of a change that nobody made.
/// <tyr-link type="verifies" target="16b03083-da1f-4141-8bc0-95968953b0a8"></tyr-link>
/// </tyr-item>
#[test]
fn a_draft_of_an_older_tyr_goes_on() {
    let links = [
        own("refines", "", 2, SEEN),
        own("refines", "", 3, SEEN),
        own("tested_by", "", 8, SEEN),
    ];
    let by = own("refines", "", 1, SEEN);
    let other = item(9, "req", "F-9", "Other.", &by);
    let f1 = item(1, "req", "F-1", TEXT, &links.join("\n"));
    let f = Family::new(&(f1 + &other), 0);
    let mut ws = f.open();
    let mut now = asked(&ws);
    now.links[3] = Some(New);
    now.edit(true, "The lamp shines.".into());
    let mut old = serde_json::to_value(&now).unwrap();
    // As f0cc452a wrote it.
    old["shown"]["links"].as_array_mut().unwrap().drain(..3);
    old["shown"]["links"][0]
        .as_object_mut()
        .unwrap()
        .remove("way");
    old["links"].as_array_mut().unwrap().drain(..3);
    old["of"].as_array_mut().unwrap().drain(..3);
    let left_out = &mut old["shown"]["like"]["left_out"];
    (left_out.as_array_mut().unwrap()).push("tested_by → T-8 (downstream)".into());
    let mut form: form::Form = serde_json::from_value(old).unwrap();
    let was = f.all();
    let e = write(&mut ws, &form).unwrap_err();
    assert_eq!(e.kind, crate::ErrorKind::Conflict, "{e}");
    assert_eq!(f.all(), was);
    form.follow(form::shown(&ws, "F-1").unwrap());
    assert_eq!(form, now);
    assert!(form.changed.is_empty());
    write(&mut ws, &form).unwrap();
}
