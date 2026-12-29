//! The tests of a diff limited by a query (ADR 0066).

use std::path::Path;

use super::*;
use crate::api::list::{ListArgs, list};
use crate::api::{Access, diff::diff};
use crate::vcs::testing::{git, has_git};

fn id(n: usize) -> String {
    format!("{n:08}-2222-4222-8222-222222222222")
}

/// The pump: requirements, some for an option (`needs`, also of a whole document).
const PUMP: &str = "\
id: t/pump
vcs: git
field_types:
  - {name: option, type: enum, values: [display, radio]}
items:
  - name: req
    fields:
      - {name: key, type: string, unique: true}
      - {name: needs, type: option, multiple: true}
      - {name: owner, type: string}
      - {name: label, derive: '{doc.tier}/{owner}'}
  - name: test
links:
  - {name: verifies, from: [test], to: [req]}
documents:
  fields:
    - {name: needs, type: option, multiple: true}
    - {name: tier, type: string}
";

/// The basic pump: no option.
const BASIC: &str = "type == \"req\" && (needs + doc.needs).size() == 0";

/// An item of `ty` with attributes `attrs`, its text and what stands in its tags.
fn item(n: usize, ty: &str, attrs: &str, text: &str, inside: &str) -> String {
    let key = match ty {
        "req" => format!("<tyr-field name=\"key\">R-{n}</tyr-field>\n"),
        "scope" => "<tyr-field name=\"key\">SCOPE-1</tyr-field>\n".into(),
        _ => String::new(),
    };
    format!(
        "```xml tyr\n<tyr-item id=\"{}\" type=\"{ty}\"{attrs}>\n```\n\n{text}\n\n\
         ```xml tyr\n{key}{inside}</tyr-item>\n```\n\n",
        id(n)
    )
}

fn req(n: usize, attrs: &str) -> String {
    item(n, "req", attrs, &format!("The pump does {n}."), "")
}

fn verifies(n: usize) -> String {
    let link = format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(n));
    item(100 + n, "test", "", &format!("Try {n}."), &link)
}

fn doc(attrs: &str, items: &[String]) -> String {
    let tag = match attrs {
        "" => String::new(),
        a => format!("```xml tyr\n<tyr-doc {a}/>\n```\n\n"),
    };
    format!("# Part\n\n{tag}{}", items.concat())
}

struct Repos {
    d: tempfile::TempDir,
}

impl Repos {
    fn new() -> Repos {
        Repos {
            d: tempfile::tempdir().unwrap(),
        }
    }

    fn write(&self, path: &str, text: &str) {
        let p = self.d.path().join(path);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, text).unwrap();
    }

    fn git(&self, dir: &str, args: &[&str]) {
        git(&self.d.path().join(dir), args);
    }

    fn commit(&self, dir: &str, tag: &str) {
        if !self.d.path().join(dir).join(".git").exists() {
            self.git(dir, &["init", "-q"]);
        }
        self.git(dir, &["add", "-A"]);
        self.git(dir, &["commit", "-qm", tag]);
        self.git(dir, &["tag", tag]);
    }

    fn open(&self, dir: &str) -> Workspace {
        Workspace::open(&self.d.path().join(dir), Access::ReadOnly).unwrap()
    }

    /// The pump with its versions `v1` and `v2`.
    fn pump() -> Repos {
        let r = Repos::new();
        r.write("pump/tyr-model.yaml", PUMP);
        r.write(
            "pump/flow.md",
            &doc(
                "tier=\"a\"",
                &[
                    req(1, " owner=\"ann\""),
                    req(2, " owner=\"cy\""),
                    req(3, " needs=\"radio\""),
                    req(4, ""),
                    req(5, ""),
                    req(6, ""),
                    req(7, " needs=\"display\""),
                    req(8, " owner=\"ann\""),
                    verifies(1),
                    verifies(7),
                ],
            ),
        );
        r.write("pump/lamp.md", &doc("needs=\"display\"", &[req(9, "")]));
        r.write("pump/power.md", &doc("", &[req(20, "")]));
        r.commit("pump", "v1");
        let model = PUMP.replace(
            "      - {name: owner,",
            "      - {name: part, type: string}\n      - {name: owner,",
        );
        r.write("pump/tyr-model.yaml", &model);
        r.write(
            "pump/flow.md",
            &doc(
                "tier=\"b\"",
                &[
                    item(
                        1,
                        "req",
                        " owner=\"bo\"",
                        "The pump stops within 40 ms.",
                        "",
                    ),
                    // Gets the radio's requirement, loses one to the display; one is gone,
                    // one obsolete, one moved, one of the other variant and one that only
                    // changed its owner.
                    req(2, " owner=\"cy\""),
                    req(3, ""),
                    req(4, " needs=\"display\""),
                    req(6, " obsolete=\"true\""),
                    item(7, "req", " needs=\"display\"", "The display shows 7.", ""),
                    req(8, " owner=\"bo\""),
                    verifies(1),
                    verifies(2),
                ],
            ),
        );
        r.write("pump/lamp.md", &doc("", &[req(9, "")]));
        r.write("pump/power.md", &doc("", &[req(20, ""), req(10, "")]));
        r.commit("pump", "v2");
        r
    }

    /// The shop, which uses the pump in a repository of its own: its `r1` names the pump's
    /// `v1` and takes no option, its `r2` names `v2` and takes the radio.
    fn shop() -> Repos {
        let r = Repos::pump();
        r.shop_at(Some("v1"), "");
        r.commit("shop", "r1");
        r.shop_at(Some("v2"), "\"radio\"");
        r.commit("shop", "r2");
        r
    }

    fn shop_at(&self, version: Option<&str>, options: &str) {
        let version = version.map_or(String::new(), |v| format!(", version: {v}"));
        self.write(
            "shop/tyr-model.yaml",
            &format!(
                "id: t/shop\nvcs: git\nexternals:\n  - {{id: t/pump, path: ../pump{version}}}\n\
                 items:\n  - name: scope\n    selection: true\n    fields:\n      \
                 - {{name: key, type: string, unique: true}}\n"
            ),
        );
        let query = format!(
            "<tyr-list>\n<tyr-query project=\"t/pump\" \
             q='type == \"req\" && (needs + doc.needs).all(x, x in [{options}])'/>\n</tyr-list>\n"
        );
        self.write(
            "shop/scope.md",
            &doc(
                "",
                &[item(90, "scope", "", &format!("Ours.\n\n{query}"), "")],
            ),
        );
    }
}

fn args(base: &str, head: &str, query: &str) -> DiffArgs {
    let rev = |r: &str| (!r.is_empty()).then(|| r.to_string());
    DiffArgs {
        base: rev(base),
        head: rev(head),
        query: Some(query.into()),
        ..DiffArgs::default()
    }
}

/// `R-1 modified`, `R-9 entered: why` of each item, with the parts shown.
fn rows(r: &DiffResult) -> Vec<String> {
    (r.items.iter())
        .map(|d| {
            let what = match d.in_query {
                Some(q) => format!("{q:?}"),
                None => format!("{:?}", d.change),
            };
            let mut parts: Vec<String> = d.fields.iter().map(|f| f.name.clone()).collect();
            parts.extend(d.text.is_some().then(|| "text".to_string()));
            parts.extend((!d.links.is_empty()).then(|| "links".to_string()));
            let because = (d.because.iter())
                .map(|b| format!(": {b}"))
                .collect::<String>();
            let name = d.item.key.as_ref().unwrap_or(&d.item.short_id);
            format!(
                "{name} {} [{}]{because}",
                what.to_lowercase(),
                parts.join(" ")
            )
        })
        .collect()
}

fn of(r: &DiffResult) -> &Narrowed {
    r.narrowed.as_ref().expect("a diff by a query")
}

/// The ids that `tyr list -q` finds in the project in `dir`, and in those it lists.
fn listed(dir: &Path, query: &str) -> BTreeSet<String> {
    let ws = Workspace::open(dir, Access::ReadOnly).unwrap();
    let mut out = BTreeSet::new();
    let mut asked = 0;
    for project in [None, Some("t/pump".to_string())] {
        if project.is_some() && ws.project_index("t/pump").unwrap() == Some(0) {
            continue;
        }
        let args = ListArgs {
            query: Some(query.into()),
            project,
            ..ListArgs::default()
        };
        if let Ok(r) = list(&ws, &args) {
            asked += 1;
            out.extend(r.items.into_iter().map(|i| i.summary.id));
        }
    }
    assert!(asked > 0, "{query} is refused in {}", dir.display());
    out
}

/// <tyr-item id="6ddb9561-4591-408d-bd4d-5ed324087bdf" type="unittest">
/// What changed for the pump without options between two versions: an item reworded, new,
/// gone, obsolete, one that lost an option and one that took it, and one unchanged whose
/// document lost it, with what brought each in or out; not the other variant's. What is
/// not listed is counted by type, the changes with it are those of the diff without a
/// query, and `--only` and `--field` count the parts they hide, the model's changes still
/// counted.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn what_changed_for_a_variant() {
    if !has_git() {
        return;
    }
    let r = Repos::pump();
    let ws = r.open("pump");
    let whole = diff(&ws, &args("v1", "v2", BASIC)).unwrap();
    assert_eq!(
        rows(&whole),
        [
            "R-1 modified [owner text]",
            "R-3 entered [needs]",
            "R-4 left [needs]",
            "R-5 removed [key text]",
            "R-6 left [obsolete]",
            "R-8 modified [owner]",
            "R-9 entered []: its document: needs: display → (none)",
            "R-10 added [key text]",
        ]
    );
    let nine = &whole.items[6];
    assert_eq!(nine.change, ItemChange::Unchanged);
    let n = of(&whole);
    assert_eq!(
        n.found,
        Found {
            base: Some(7),
            head: Some(7),
            change: Some(FoundChange {
                more: 3,
                new: 1,
                fewer: 3,
                removed: 1
            }),
        }
    );
    let types =
        |n: &Narrowed| -> Vec<(String, usize)> { n.left_out.types.clone().into_iter().collect() };
    let not_found = [
        ("req".to_string(), 1),
        ("test".to_string(), 2),
        ("tyr-doc".to_string(), 2),
    ];
    assert_eq!(types(n), not_found);
    assert_eq!((n.left_out.model, n.left_out.items), (1, 0));
    assert!(n.incomplete.is_empty(), "{:?}", n.incomplete);
    // With what is counted, no change of the diff without a query is missing.
    let plain = diff(
        &ws,
        &DiffArgs {
            query: None,
            ..args("v1", "v2", BASIC)
        },
    )
    .unwrap();
    let shown = |r: &DiffResult| {
        (r.items.iter())
            .filter(|d| d.change != ItemChange::Unchanged)
            .count()
    };
    let counted = |r: &DiffResult| {
        let l = &of(r).left_out;
        shown(r) + l.items + l.types.values().sum::<usize>()
    };
    assert_eq!(counted(&whole), plain.items.len());
    assert_eq!(n.left_out.model, plain.model.len());

    let some = diff(
        &ws,
        &DiffArgs {
            only: vec![Part::Text],
            fields: vec!["needs".into()],
            ..args("v1", "v2", BASIC)
        },
    )
    .unwrap();
    assert_eq!(
        rows(&some),
        [
            "R-1 modified [text]",
            "R-3 entered [needs]",
            "R-4 left [needs]",
            "R-5 removed [text]",
            // Asked for or not: it says why.
            "R-6 left [obsolete]",
            "R-9 entered []: its document: needs: display → (none)",
            "R-10 added [text]",
        ]
    );
    let l = &of(&some).left_out;
    assert_eq!((l.items, l.also, l.model), (1, 1, 1));
    assert_eq!(l.parts, BTreeMap::from([("owner".to_string(), 2)]));
    assert_eq!(types(of(&some)), not_found);
    assert_eq!(counted(&some), plain.items.len());

    // A derived field that the document's changed.
    let label = diff(&ws, &args("v1", "v2", "label == \"a/cy\"")).unwrap();
    assert_eq!(
        rows(&label),
        ["R-2 left []: label: a/cy → b/cy; its document: tier: a → b"]
    );

    // Nothing listed: still all counted.
    let none = diff(&ws, &args("v1", "v2", "key == \"R-2\"")).unwrap();
    assert!(none.items.is_empty());
    assert_eq!(counted(&none), plain.items.len());
    assert_eq!(of(&none).left_out.model, 1);
}

/// <tyr-item id="0dc98246-b5b3-4f39-8423-1ae755a9767f" type="unittest">
/// The items a diff's query finds in each version, and so those that came in and went out,
/// are the ones `tyr list --query` finds in a checkout of that version: by a field, a
/// document's field, a derived field, links from and to an item, `obsolete`, and over
/// another project at the version the model named then, by the asking project's own
/// selection then; also against the working tree.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn finds_what_list_finds_in_a_checkout() {
    if !has_git() {
        return;
    }
    let r = Repos::shop();
    let out = r.d.path().join("out");
    // Each version of the shop beside the version of the pump it names.
    for (at, shop, pump) in [("a", "r1", "v1"), ("b", "r2", "v2")] {
        for (dir, rev) in [("shop", shop), ("pump", pump)] {
            let to = out.join(at).join(dir);
            std::fs::create_dir_all(to.parent().unwrap()).unwrap();
            r.git(dir, &["worktree", "add", "-q", to.to_str().unwrap(), rev]);
        }
    }
    let queries = [
        "needs.size() > 0",
        BASIC,
        "type == \"req\" && doc.tier == \"a\"",
        "label.endsWith(\"/bo\")",
        "type == \"req\" && linked_from(\"verifies\")",
        "type == \"req\" && !linked_from(\"verifies\")",
        "reaches(\"R-1\")",
        "obsolete",
        "type == \"req\" && !obsolete",
        "type == \"req\"",
    ];
    let mut cases: Vec<(&str, &str, &str, &str)> =
        queries.iter().map(|q| ("pump", "v1", "v2", *q)).collect();
    cases.extend(queries.iter().map(|q| ("pump", "v1", "", *q)));
    cases.extend(queries.iter().map(|q| ("shop", "r1", "r2", *q)));
    for q in [
        "selected(\"scope\")",
        "type == \"req\" && !selected(\"scope\")",
    ] {
        cases.push(("shop", "r1", "r2", q));
    }
    let mut both_ways = 0;
    for (dir, base, head, q) in cases {
        let d = diff(&r.open(dir), &args(base, head, q)).unwrap();
        let n = of(&d);
        assert!(n.incomplete.is_empty(), "{dir} {q}: {:?}", n.incomplete);
        let (was, now) = (
            listed(&out.join("a").join(dir), q),
            listed(&out.join("b").join(dir), q),
        );
        assert_eq!(n.found.base, Some(was.len()), "{dir} {q}");
        assert_eq!(n.found.head, Some(now.len()), "{dir} {q}");
        let ids = |new: ItemChange, flip: InQuery| -> BTreeSet<String> {
            (d.items.iter())
                .filter(|d| d.change == new || d.in_query == Some(flip))
                .map(|d| d.item.id.clone())
                .collect()
        };
        let came: BTreeSet<String> = now.difference(&was).cloned().collect();
        let went: BTreeSet<String> = was.difference(&now).cloned().collect();
        assert_eq!(ids(ItemChange::Added, InQuery::Entered), came, "{dir} {q}");
        assert_eq!(ids(ItemChange::Removed, InQuery::Left), went, "{dir} {q}");
        let c = n.found.change.as_ref().unwrap();
        assert_eq!((c.more, c.fewer), (came.len(), went.len()), "{dir} {q}");
        both_ways += usize::from(!came.is_empty() && !went.is_empty());
    }
    assert!(
        both_ways > 10,
        "the versions differ too little: {both_ways}"
    );
}

/// <tyr-item id="0bbd1abb-ff63-4185-85b0-8c06c503da02" type="unittest">
/// A diff by a query in a project that uses another in a repository of its own: a changed
/// selection and the other project's changes each say what brought an item in or out, also
/// where both changed; without `--base` the other project is compared from the version the
/// last commit names, so that a version not committed yet can be looked at.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn what_changed_for_a_project_that_uses_part() {
    if !has_git() {
        return;
    }
    let q = "selected(\"scope\")";
    let r = Repos::shop();
    let d = diff(&r.open("shop"), &args("r1", "r2", q)).unwrap();
    let rows_ = rows(&d);
    assert!(
        rows_.contains(
            &"R-9 entered []: its document: needs: display → (none); SCOPE-1 changed".to_string()
        ),
        "{rows_:?}"
    );
    assert!(
        rows_.contains(&"R-6 left [obsolete]".to_string()),
        "{rows_:?}"
    );
    // Its own item and both models are counted.
    assert_eq!(of(&d).left_out.types["scope"], 1);
    assert_eq!(of(&d).left_out.model, 2);

    // Only the selection changed.
    r.shop_at(Some("v2"), "\"radio\", \"display\"");
    r.commit("shop", "r3");
    let d = diff(&r.open("shop"), &args("r2", "r3", q)).unwrap();
    assert_eq!(
        rows(&d),
        [
            "R-4 entered []: SCOPE-1 changed",
            "R-7 entered []: SCOPE-1 changed"
        ]
    );

    // The version is taken back, not committed: what would that change?
    r.shop_at(Some("v1"), "\"radio\", \"display\"");
    r.git("pump", &["checkout", "-q", "v1"]);
    let d = diff(&r.open("shop"), &args("", "", q)).unwrap();
    let back = rows(&d);
    assert!(
        back.contains(&"R-5 added [key text]".to_string())
            && back.contains(&"R-10 removed [key text]".to_string()),
        "{back:?}"
    );
    assert!(of(&d).incomplete.is_empty());
}

/// <tyr-item id="ace97544-b30f-470e-a282-c979b6ee01c9" type="unittest">
/// What cannot be asked is never "nothing changed": another project whose version one side
/// does not name, one that is not there, a field that one version's model lacks and a model
/// that does not load each make the answer incomplete, say why, and bring no item in or
/// out; the changed items it is not known of are counted apart. A project whose model has
/// nothing the query asks for is only named. A query that can match in neither version is
/// refused.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn what_is_not_known_is_said() {
    if !has_git() {
        return;
    }
    let r = Repos::pump();
    let none_moved = |d: &DiffResult| d.items.iter().all(|i| i.in_query.is_none());
    // A field only the new model has.
    let ws = r.open("pump");
    let d = diff(
        &ws,
        &args("v1", "v2", "type == \"req\" && !has(fields.part)"),
    )
    .unwrap();
    let n = of(&d);
    assert_eq!(n.incomplete.len(), 1, "{:?}", n.incomplete);
    assert!(
        n.incomplete[0].starts_with("this project cannot be asked at v1: ")
            && n.incomplete[0].contains("'part'"),
        "{:?}",
        n.incomplete
    );
    assert_eq!((n.found.base, n.found.head), (None, Some(9)));
    assert_eq!(n.found.change, None);
    assert!(none_moved(&d) && d.differs());
    // R-5 was removed: whether the query would have found it is not known, nor of the one
    // that is obsolete now.
    assert_eq!(n.left_out.not_asked["req"], 2, "{:?}", n.left_out);
    // In neither.
    for q in ["parts == \"x\"", "type == \"rek\"", "needs == \"radio\""] {
        let e = diff(&ws, &args("v1", "v2", q)).unwrap_err();
        assert_eq!(e.kind, ErrorKind::InvalidInput, "{q}: {}", e.message);
    }

    // The shop names no version at the base.
    r.shop_at(None, "");
    r.commit("shop", "n1");
    r.shop_at(Some("v2"), "\"radio\"");
    r.commit("shop", "n2");
    for q in ["type == \"req\"", "selected(\"scope\")", BASIC] {
        for (base, head) in [("n1", "n2"), ("n1", "")] {
            let d = diff(&r.open("shop"), &args(base, head, q)).unwrap();
            assert_eq!(
                of(&d).incomplete,
                ["t/pump is not compared: at n1 this project's model names no version of it"],
                "{q}"
            );
            assert!(d.items.is_empty() && d.differs(), "{q}: {:?}", rows(&d));
        }
    }
    // One that has nothing of what is asked for is no gap, but named.
    let d = diff(&r.open("shop"), &args("n1", "n2", "type == \"scope\"")).unwrap();
    assert!(of(&d).incomplete.is_empty(), "{:?}", of(&d).incomplete);
    assert_eq!(of(&d).left_out.projects, ["t/pump"]);
    assert_eq!(rows(&d), ["SCOPE-1 modified [text]"]);

    // A model that does not load, at one version.
    r.write("pump/tyr-model.yaml", "id: t/pump\nvcs: git\nitems: 3\n");
    r.commit("pump", "bad");
    r.write("pump/tyr-model.yaml", PUMP);
    let ws = r.open("pump");
    let d = diff(&ws, &args("bad", "", BASIC)).unwrap();
    assert!(
        of(&d).incomplete[0].starts_with("this project cannot be asked at bad: the model"),
        "{:?}",
        of(&d).incomplete
    );
    assert!(none_moved(&d));
    let e = diff(&ws, &args("bad", "bad", BASIC)).unwrap_err();
    assert!(e.message.contains("does not load"), "{}", e.message);

    // The other project is not there: the shop in a place without the pump beside it. The
    // pump isn't renamed, since Windows may hold a folder a while after git ran in it.
    let alone = r.d.path().join("alone/shop");
    r.git(
        "shop",
        &["worktree", "add", "-q", alone.to_str().unwrap(), "n2"],
    );
    let d = diff(&r.open("alone/shop"), &args("n1", "n2", "type == \"req\""));
    let e = d.unwrap_err();
    assert!(
        e.message.contains("unknown item type 'req'"),
        "{}",
        e.message
    );
    let d = diff(
        &r.open("alone/shop"),
        &args("n1", "n2", "type == \"scope\""),
    )
    .unwrap();
    assert!(of(&d).incomplete[0].contains("t/pump is not compared: it is not available"));
}

/// <tyr-item id="fc19d4f2-8c18-4c0a-a89b-cdbec830275c" type="unittest">
/// A project read as it is now in one version only brings no item of another in or out: a
/// query that follows links into it lists none of those found in one version only, and
/// says how many there are.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn links_into_what_is_not_known_move_nothing() {
    if !has_git() {
        return;
    }
    let r = Repos::new();
    let hub = |version: &str| {
        r.write(
            "hub/tyr-model.yaml",
            &format!(
                "id: t/hub\nvcs: git\nexternals:\n  - {{id: t/user, path: ../user{version}}}\n\
                 items:\n  - name: req\n    fields: [{{name: key, type: string, unique: true}}]\n"
            ),
        );
    };
    r.write(
        "user/tyr-model.yaml",
        "id: t/user\nvcs: git\nexternals:\n  - {id: t/hub, path: ../hub}\nitems:\n  \
         - name: use\nlinks:\n  - {name: takes, from: [use], to: t/hub:req}\n",
    );
    r.write(
        "user/uses.md",
        &doc("", &[item(80, "use", "", "We use none.", "")]),
    );
    r.commit("user", "u1");
    let link = format!(
        "<tyr-link type=\"takes\" target=\"{}\" project=\"t/hub\"/>\n",
        id(1)
    );
    r.write(
        "user/uses.md",
        &doc("", &[item(80, "use", "", "We use one.", &link)]),
    );
    r.commit("user", "u2");
    hub("");
    r.write("hub/reqs.md", &doc("", &[req(1, ""), req(2, "")]));
    r.commit("hub", "h1");
    hub(", version: u1");
    r.commit("hub", "h2");
    hub(", version: u2");
    r.commit("hub", "h3");
    let q = "type == \"req\" && linked_from(\"takes\")";
    let ws = r.open("hub");
    // Known in both: the link of the other project brought it in.
    let d = diff(&ws, &args("h2", "h3", q)).unwrap();
    assert_eq!(
        rows(&d),
        ["R-1 entered []: a link to it, an item it is linked with, or the model changed"]
    );
    assert!(of(&d).incomplete.is_empty(), "{:?}", of(&d).incomplete);
    // At `h1` it is read as it is now, with the link that `u1` lacks.
    let d = diff(&ws, &args("h1", "h2", q)).unwrap();
    assert!(d.items.is_empty(), "{:?}", rows(&d));
    let n = of(&d);
    assert_eq!(n.incomplete.len(), 2, "{:?}", n.incomplete);
    assert!(n.incomplete[0].starts_with("t/user is not compared: at h1 "));
    assert!(n.incomplete[1].starts_with("1 item found in one version only is not listed"));
    assert_eq!(n.found.change, None);
    // With paths no other project is compared, but its links count as much.
    let within = |q: &str| DiffArgs {
        paths: vec!["reqs.md".into()],
        ..args("h1", "h2", q)
    };
    let d = diff(&ws, &within(q)).unwrap();
    assert!(d.items.is_empty(), "{:?}", rows(&d));
    let n = of(&d);
    assert!(
        n.incomplete[0].starts_with("t/user cannot be asked for its links: at h1 "),
        "{:?}",
        n.incomplete
    );
    assert_eq!((n.incomplete.len(), &n.found.change), (2, &None));
    assert!(d.differs());
    // A query that follows no link needs it not.
    let d = diff(&ws, &within("type == \"req\"")).unwrap();
    assert!(of(&d).incomplete.is_empty() && !d.differs());
}

/// <tyr-item id="bcee8f71-b8b3-412c-a1dd-eb89daa3937c" type="unittest">
/// A diff by a query of one commit: of the first one, before which there is nothing, every
/// item found is new; of a later one, the version before it is asked. Paths limit what is
/// listed and counted to items that are, or were, in them; the model's changes are counted
/// all the same. An item and a query exclude each other, and a blank query is none.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn of_one_commit_and_within_paths() {
    if !has_git() {
        return;
    }
    let r = Repos::pump();
    let ws = r.open("pump");
    let commit = |c: &str| DiffArgs {
        commit: Some(c.into()),
        ..args("", "", BASIC)
    };
    let d = diff(&ws, &commit("v1")).unwrap();
    let c = of(&d).found.change.clone().unwrap();
    assert_eq!((of(&d).found.base, c.more, c.new), (Some(0), 7, 7));
    assert!(d.items.iter().all(|i| i.change == ItemChange::Added) && d.items.len() == 7);
    assert!(of(&d).incomplete.is_empty());
    let two = diff(&ws, &commit("v2")).unwrap();
    assert_eq!(
        rows(&two),
        rows(&diff(&ws, &args("v1", "v2", BASIC)).unwrap())
    );

    let lamp = DiffArgs {
        paths: vec!["lamp.md".into()],
        ..args("v1", "v2", BASIC)
    };
    let d = diff(&ws, &lamp).unwrap();
    assert_eq!(rows(&d).len(), 1);
    assert_eq!((of(&d).found.base, of(&d).found.head), (Some(0), Some(1)));
    assert_eq!(
        of(&d).left_out.types,
        BTreeMap::from([("tyr-doc".into(), 1)])
    );
    assert_eq!(of(&d).left_out.model, 1);

    let one = DiffArgs {
        item: Some("R-1".into()),
        ..args("v1", "v2", BASIC)
    };
    let e = diff(&ws, &one).unwrap_err();
    assert!(e.message.contains("not both"), "{}", e.message);
    assert!(
        diff(&ws, &args("v1", "v2", " "))
            .unwrap()
            .narrowed
            .is_none()
    );
}

/// <tyr-item id="125373d6-74bf-47f2-a0e3-017b29d72b4b" type="unittest">
/// An item found that one version alone reads, its file unchanged (an ignore file, or the
/// file types of the model, changed), is listed as new or gone with that reason, and one
/// without an id makes the answer incomplete rather than vanish.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn a_file_read_in_one_version_only() {
    if !has_git() {
        return;
    }
    let r = Repos::pump();
    r.write("pump/.tyrignore", "power.md\n");
    r.commit("pump", "v3");
    let ws = r.open("pump");
    let d = diff(&ws, &args("v2", "v3", BASIC)).unwrap();
    let gone: Vec<&str> = (d.items.iter())
        .filter(|i| i.change == ItemChange::Removed)
        .filter_map(|i| i.item.key.as_deref())
        .collect();
    assert_eq!(gone, ["R-20", "R-10"], "{:?}", rows(&d));
    let c = of(&d).found.change.clone().unwrap();
    assert_eq!((c.fewer, c.removed), (2, 2));
    // Those it does not find are counted, though no file of items changed.
    let d = diff(&ws, &args("v2", "v3", "key == \"R-1\"")).unwrap();
    assert_eq!(of(&d).left_out.types.get("req"), Some(&2), "{:?}", of(&d));

    // Files that the model here does not read: what changed in them is counted, and an item
    // found there is not said to be in an unchanged file.
    let power = |text: &str, more: &[String]| {
        let items = [&[item(70, "req", "", text, "")], more].concat();
        r.write("pump/old.mdx", &doc("", &items));
    };
    let model = std::fs::read_to_string(r.d.path().join("pump/tyr-model.yaml")).unwrap();
    let mdx = "files:\n  - {name: markdown, extensions: [.md, .mdx]}\n";
    r.write("pump/tyr-model.yaml", &format!("{model}{mdx}"));
    power("It is loud.", &[]);
    r.commit("pump", "v4");
    power("It is silent.", &[item(71, "req", "", "It is new.", "")]);
    r.commit("pump", "v5");
    r.write("pump/tyr-model.yaml", &model);
    let ws = r.open("pump");
    let d = diff(&ws, &args("v4", "v5", "key == \"R-1\"")).unwrap();
    assert_eq!(of(&d).left_out.types.get("req"), Some(&2), "{:?}", of(&d));
    let d = diff(&ws, &args("v4", "v5", &format!("id == \"{}\"", id(71)))).unwrap();
    let because = d.items[0].because.as_deref().unwrap();
    assert!(
        because.starts_with("the model here does not read its file"),
        "{because}"
    );
    assert!(!of(&d).incomplete.is_empty() && d.differs());
    std::fs::remove_file(r.d.path().join("pump/old.mdx")).unwrap();

    let new = "```xml tyr\n<tyr-item type=\"req\">\n```\n\nNew.\n\n```xml tyr\n</tyr-item>\n```\n";
    r.write("pump/new.md", &format!("# New\n\n{new}"));
    let d = diff(&r.open("pump"), &args("v3", "", BASIC)).unwrap();
    assert!(
        of(&d).incomplete[0].contains("1 item that the query finds has no id"),
        "{:?}",
        of(&d).incomplete
    );
}

/// <tyr-item id="f78833ea-fafe-4278-a324-be2a16f863ec" type="unittest">
/// The work of a diff by a query grows with the items, not with their square.
/// <tyr-link type="verifies" target="378bda14-6981-4735-afd3-3aa9f78cc71c"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_grows_linearly() {
    if !has_git() {
        return;
    }
    let project = |n: usize| {
        let r = Repos::new();
        r.write("pump/tyr-model.yaml", PUMP);
        for (tag, text) in [("v1", "does"), ("v2", "shall do")] {
            let items: Vec<String> = (1..=n)
                .map(|i| item(i, "req", "", &format!("The pump {text} {i}."), ""))
                .collect();
            r.write("pump/flow.md", &doc("", &items));
            r.commit("pump", tag);
        }
        r
    };
    let (small, large) = (project(20), project(320));
    let (a, b) = (small.open("pump"), large.open("pump"));
    let run = |ws: &Workspace| {
        let d = diff(ws, &args("v1", "v2", BASIC)).unwrap();
        assert!(d.items.len() >= 20);
    };
    let g = crate::growth::growth(20, || run(&a), || run(&b));
    assert!(g.ratio() < crate::growth::LIMIT, "{g}");
}

/// <tyr-item id="7f8d7940-b38f-43e5-a3e8-7506b713bd12" type="unittest">
/// `--field` takes a field that only another project has, with and without a query, in
/// `diff` and `log`; one that no model has is refused, naming those there are.
/// <tyr-link type="verifies" target="47989c3a-cdf9-4316-aca3-aabdcbbd5112"></tyr-link>
/// </tyr-item>
#[test]
fn a_field_of_another_project() {
    if !has_git() {
        return;
    }
    let r = Repos::shop();
    let ws = r.open("shop");
    for query in [Some("type == \"req\"".to_string()), None] {
        let some = |field: &str| DiffArgs {
            fields: vec![field.into()],
            query: query.clone(),
            ..args("r1", "r2", "")
        };
        let d = diff(&ws, &some("needs")).unwrap();
        let changed = rows(&d);
        assert!(
            changed.contains(&"R-3 modified [needs]".to_string()),
            "{changed:?}"
        );
        // Without a query the document too, which has the field.
        let document = changed.contains(&"lamp.md modified [needs]".to_string());
        assert_eq!(document, query.is_none(), "{changed:?}");
        let e = diff(&ws, &some("need")).unwrap_err();
        assert!(
            e.message
                .starts_with("the model has no field 'need', nor has that of another")
                && e.message.contains("needs"),
            "{}",
            e.message
        );
    }
    let log = crate::api::history::LogArgs {
        fields: vec!["needs".into()],
        patch: true,
        ..Default::default()
    };
    crate::api::history::log(&ws, &log).unwrap();
}
