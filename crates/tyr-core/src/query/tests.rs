//! The tests of `query.rs`.

/// <tyr-item id="2daf1b07-63d3-4294-ab86-792c749201e7" type="unittest">
/// A hole that computes in decimals writes its whole numbers as decimals, but never
/// inside a string, which keeps any text as it is (`"större"`), escapes too.
/// <tyr-link type="verifies" target="4c852b31-a71e-4147-b69e-87542e0c14ba"></tyr-link>
/// </tyr-item>
#[test]
fn decimal_holes_keep_their_strings() {
    assert_eq!(
        decimal_literals(r#"x * 2 > 3 ? "större 1" : 'mindre \' 2'"#),
        r#"x * 2.0 > 3.0 ? "större 1" : 'mindre \' 2'"#
    );
    let e = ValueExpr::compile(r#"x * 2 > 3 ? "större" : "mindre""#, true).unwrap();
    let v = e
        .eval(&|n: &str| (n == "x").then(|| serde_json::json!(2)))
        .unwrap();
    assert_eq!(v, Some(serde_json::json!("större")));
}
use super::*;
use crate::model::Model;

fn project() -> (tempfile::TempDir, Arc<Project>) {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: sys\n  - name: sw\n    fields:\n      - {name: asil, type: {type: enum, values: [A, B, C, D]}}\n      - {name: prio, type: int}\n      - {name: key, type: {type: pattern, regex: 'R-\\d+'}, unique: true}\nlinks:\n  - {name: refines, from: sw, to: sys}\n  - {name: relates}\n",
        )
        .unwrap();
    let s = "11111111-1111-4111-8111-111111111111";
    let w1 = "22222222-2222-4222-8222-222222222222";
    let w2 = "33333333-3333-4333-8333-333333333333";
    std::fs::write(
            d.path().join("r.md"),
            format!(
                "<tyr-item id=\"{s}\" type=\"sys\">\nBrake system\n</tyr-item>\n\
                 <tyr-item id=\"{w1}\" type=\"sw\" asil=\"C\" prio=\"3\" key=\"R-1\">\nBrake latency\n<tyr-link type=\"refines\" target=\"{s}\"/>\n</tyr-item>\n\
                 <tyr-item id=\"{w2}\" type=\"sw\" asil=\"A\">\nLogging\n<tyr-link type=\"relates\" target=\"{w1}\"/>\n</tyr-item>\n"
            ),
        )
        .unwrap();
    let m = Model::discover(d.path()).unwrap();
    let p = Arc::new(Project::scan(m));
    (d, p)
}

/// <tyr-item id="8e3f1c52-6a7d-4b09-b1e4-9c2d5a7f3e10" type="unittest">
/// What is typed in a search box is read as words unless it has an operator, a quote,
/// a call or a negation, or is `obsolete`; words match title, key, text or text fields in
/// any case, every word, spread over them as they may be: those all in the title or key
/// ranked first, then with the text, then with fields, naming the fields that hold what
/// nothing else has. The text is read only when needed, the fields after it.
/// <tyr-link type="verifies" target="a5e954e1-4558-4af6-8578-3abbad9956e8"></tyr-link>
/// </tyr-item>
#[test]
fn words_or_query() {
    use QueryMode::*;
    for (text, mode) in [
        ("", Empty),
        ("   ", Empty),
        ("brake pressure", Text),
        ("STK-5", Text),
        ("Brake (front)", Text),
        ("v1.2 release", Text),
        ("lights in the cabin", Text),
        ("type == \"sw-req\"", Cel),
        ("asil != 'A'", Cel),
        ("prio >= 2", Cel),
        ("prio > 2", Cel),
        ("asil in [\"C\", \"D\"]", Cel),
        ("title.contains(\"x\")", Cel),
        ("size(tags) == 0", Cel),
        ("reaches(\"SYS-1\")", Cel),
        ("obsolete", Cel),
        ("!obsolete", Cel),
        ("a && b", Cel),
    ] {
        assert_eq!(classify(text), mode, "{text:?}");
    }
    let w = search_words("Brake  LAT");
    assert_eq!(w, ["brake", "lat"]);
    assert!(words_match(&w, Some("R-1"), "Brake latency"));
    assert!(!words_match(&w, Some("R-1"), "Brake system"));
    assert!(words_match(&search_words("r-1"), Some("R-1"), "x"));
    assert!(words_match(&[], None, "anything"));
    let no_text = || -> String { panic!("the text is read only when needed") };
    let unread = || -> Vec<(&str, String)> { panic!("the fields are read only when needed") };
    assert_eq!(
        words_rank(&w, Some("R-1"), "Brake latency", no_text, unread),
        Some((0, vec![]))
    );
    let text = || "The latency of the pedal".to_string();
    let rank = |title: &str, words: &str| {
        let fields = || {
            vec![
                ("source", "Mail of the BRAKE team".to_string()),
                ("note", "a brake, at 20 °C".to_string()),
            ]
        };
        words_rank(&search_words(words), Some("R-1"), title, text, fields)
    };
    assert_eq!(
        words_rank(&w, Some("R-1"), "Brake system", text, unread),
        Some((1, vec![]))
    );
    // A word in the title, one in the text, the last in fields: which.
    assert_eq!(
        rank("Pedal", "pedal lat brake"),
        Some((2, vec!["source", "note"]))
    );
    assert_eq!(rank("Brake", "brake °c"), Some((2, vec!["note"])));
    assert_eq!(rank("Brake", "mail °c"), Some((2, vec!["source", "note"])));
    assert_eq!(rank("Brake", "mail gone"), None);
    assert_eq!(in_fields_only(0), "");
    assert_eq!(in_fields_only(7), ", 7 in fields only");
}

fn run(p: &Arc<Project>, q: &str) -> Result<Vec<String>> {
    let g = Arc::new(Graph::new(p));
    let all: Vec<usize> = (0..p.items.len()).collect();
    Ok(Query::compile(q)?
        .filter(&World::single(p, &g), 0, &g, &all)?
        .into_iter()
        .map(|i| p.items[i].title.clone())
        .collect())
}

/// The keys of the items that `q` finds among `items`, each `(key, attributes, links to)`.
fn keys(items: &[(&str, &str, &[&str])], q: &str) -> String {
    let d = tempfile::tempdir().unwrap();
    let id = |k: &str| {
        let n = items.iter().position(|i| i.0 == k).unwrap();
        format!("{n:08x}-1111-4111-8111-111111111111")
    };
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        concat!(
            "files:\n  - {name: markdown, tags: hidden}\n",
            "items:\n  - name: req\n    fields: [{name: key, type: string, unique: true}]\n",
            "links:\n  - {name: verifies, from: req, to: req}\n",
            "  - {name: reviews, from: req, to: req}\n",
        ),
    )
    .unwrap();
    let text: String = (items.iter())
        .map(|(key, more, to)| {
            let to: String = (to.iter())
                .map(|t| format!("<tyr-link type=\"verifies\" target=\"{}\"/>\n", id(t)))
                .collect();
            let id = id(key);
            format!(
                "<tyr-item id=\"{id}\" type=\"req\" key=\"{key}\"{more}>\nT.\n{to}</tyr-item>\n\n"
            )
        })
        .collect();
    std::fs::write(d.path().join("a.md"), text).unwrap();
    let ws = crate::api::Workspace::open(d.path(), crate::api::Access::ReadOnly).unwrap();
    let args = crate::api::list::ListArgs {
        query: Some(q.into()),
        ..Default::default()
    };
    let found = crate::api::list::list(&ws, &args).unwrap_or_else(|e| panic!("{q}: {e}"));
    let keys = found.items.into_iter().filter_map(|i| i.summary.key);
    keys.collect::<Vec<_>>().join(" ")
}

/// <tyr-item id="fe87088c-4644-437a-9381-6d31f5ff4f1f" type="unittest">
/// `linked_from` does not count a link from an obsolete item, also with `!`, and counts one
/// from another item beside it. An obsolete item that is asked itself answers as any other,
/// and `links_to`, `reaches`, `reached_by` and `related` follow every link that is written.
/// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
/// </tyr-item>
#[test]
fn linked_from_leaves_out_obsolete_items() {
    let gone = " obsolete=\"true\"";
    let items: &[(&str, &str, &[&str])] = &[
        ("R-1", "", &[]),
        ("R-2", "", &[]),
        ("R-3", "", &[]),
        ("R-4", gone, &[]),
        ("T-1", "", &["R-1", "R-4"]),
        ("T-2", gone, &["R-1", "R-2"]),
    ];
    for (q, want) in [
        ("linked_from(\"verifies\")", "R-1"),
        ("!linked_from(\"verifies\") && key != \"T-1\"", "R-2 R-3"),
        ("obsolete && linked_from(\"verifies\")", "R-4"),
        ("!linked_from(\"reviews\") && key == \"R-1\"", "R-1"),
        (
            "links_to(\"verifies\") && (obsolete || !obsolete)",
            "T-1 T-2",
        ),
        ("reached_by(\"T-2\")", "R-1 R-2"),
        ("related(\"T-2\")", "R-1 R-2"),
        ("obsolete && reaches(\"R-2\", \"verifies\")", "T-2"),
    ] {
        assert_eq!(keys(items, q), want, "{q}");
    }
}

/// <tyr-item id="16d0c375-b002-4bac-ba5c-16429b3b0c69" type="unittest">
/// `key` is the field `key`, else the first unique field, else the short id; a field
/// called `key` must be unique.
/// <tyr-link type="verifies" target="3c7ee04c-2ee6-4c6e-836f-025198756b9c"></tyr-link>
/// </tyr-item>
#[test]
fn key_stands_in_for_the_id() {
    let (_d, p) = project();
    let keys = |q: &str| {
        let g = Arc::new(Graph::new(&p));
        let all: Vec<usize> = (0..p.items.len()).collect();
        Query::compile(q)
            .unwrap()
            .filter(&World::single(&p, &g), 0, &g, &all)
            .unwrap()
            .into_iter()
            .map(|i| key_or_short(&p, &p.items[i]))
            .collect::<Vec<_>>()
    };
    // Without a key, an item's key is its short id, in a query too.
    assert_eq!(keys(r#"type == "sw""#), ["R-1", "33333333"]);
    assert_eq!(keys(r#"key == "33333333""#), ["33333333"]);
    assert_eq!(keys(r#"key.startsWith("R-")"#), ["R-1"]);

    // The field `key` wins over an earlier unique field.
    let d = tempfile::tempdir().unwrap();
    let model = "items:\n  - name: a\n    fields:\n      - {name: code, type: string, unique: true}\n      - {name: key, type: string, unique: true}\n";
    std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
    std::fs::write(
            d.path().join("r.md"),
            "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"a\" code=\"C-1\" key=\"K-1\">\nA\n</tyr-item>\n",
        )
        .unwrap();
    let q = Project::scan(Model::discover(d.path()).unwrap());
    assert_eq!(key_or_short(&q, &q.items[0]), "K-1");

    // A field called `key` that is not unique is refused.
    std::fs::write(
        d.path().join("tyr-model.yaml"),
        model.replace("key, type: string, unique: true", "key, type: string"),
    )
    .unwrap();
    let e = Model::discover(d.path()).unwrap_err().to_string();
    assert!(
        e.contains("a field named 'key' is the item's key: add unique: true"),
        "{e}"
    );
}

/// <tyr-item id="38811b5b-20bd-4f02-bc92-0f4a30d6993e" type="unittest">
/// CEL queries over properties, typed fields and link functions; errors for typos.
/// <tyr-link type="verifies" target="5030f2fc-fe59-4d6b-941c-d3370283eb4d"></tyr-link>
/// </tyr-item>
#[test]
fn queries() {
    let (_d, p) = project();
    assert_eq!(
        run(&p, r#"type == "sw""#).unwrap(),
        ["Brake latency", "Logging"]
    );
    assert_eq!(run(&p, r#"asil in ["C", "D"]"#).unwrap(), ["Brake latency"]);
    assert_eq!(
        run(&p, "has(fields.prio) && prio >= 3").unwrap(),
        ["Brake latency"]
    );
    assert_eq!(run(&p, r#"data.contains("Log")"#).unwrap(), ["Logging"]);
    assert_eq!(
        run(&p, r#"links.exists(l, l.type == "refines")"#).unwrap(),
        ["Brake latency"]
    );
    assert_eq!(
        run(&p, r#"reaches("11111111")"#).unwrap(),
        ["Brake latency", "Logging"]
    );
    assert_eq!(
        run(&p, r#"reaches("11111111", "refines")"#).unwrap(),
        ["Brake latency"]
    );
    assert_eq!(run(&p, r#"reached_by("R-1")"#).unwrap(), ["Brake system"]);
    assert_eq!(
        run(&p, r#"related("R-1")"#).unwrap(),
        ["Brake system", "Logging"]
    );
    assert_eq!(
        run(&p, r#"type == "sys" && linked_from("refines")"#).unwrap(),
        ["Brake system"]
    );
    assert_eq!(run(&p, r#"key == "R-1""#).unwrap(), ["Brake latency"]);
    assert!(run(&p, r#"reaches("nope")"#).is_err());
    assert!(run(&p, "type ==").is_err());
    assert!(run(&p, "1 + 1").is_err());
    // A field some items lack: those items do not match.
    assert_eq!(run(&p, "prio > 1").unwrap(), ["Brake latency"]);
    // A name that is neither a built-in variable nor a model field is an error.
    let e = run(&p, r#"typ == "sw""#).unwrap_err().to_string();
    assert!(e.contains("unknown variable 'typ'"), "{e}");
    // A type error on every item is reported.
    assert!(run(&p, r#"title > 1"#).is_err());
}

/// <tyr-item id="f0989107-8f27-4208-adb0-935e2e721223" type="unittest">
/// A query's answer is the same whether it is given only the variables and functions
/// it reads and what the snapshot built once, or everything built for it alone: for a
/// corpus over every variable, function and error (fields named as a variable and
/// multiple fields left unset among them), each query of the examples, over the
/// opened project and an external one, cold and from what is kept; and a list's
/// rows, sorted by key or not and cut at its limit, are those of that answer.
/// <tyr-link type="verifies" target="e623cc2d-7e75-4e4a-a8fa-02f73210ff3a"></tyr-link>
/// </tyr-item>
#[test]
fn query_answers_do_not_depend_on_what_is_built_once() {
    let corpus = [
        r#"type == "sw""#,
        r#"asil in ["C", "D"]"#,
        "has(fields.prio) && prio >= 3",
        "has(fields.status) && status != \"approved\"",
        r#"data.contains("Log") || text.contains("pedal")"#,
        r#"title.contains("Brake") && key.startsWith("R")"#,
        r#"id.startsWith("1") || file.endsWith(".md") && line > 3"#,
        "obsolete",
        "!obsolete && size(links) > 0",
        r#"doc.title.contains("brake") || doc.key.endsWith(".md")"#,
        r#"has(doc.owner) && doc.owner == "Brake team""#,
        "has(fields.market) || has(doc.market) && !has(fields.status)",
        r#"links.exists(l, l.type == "refines")"#,
        r#"links.exists(id, id.type == "verifies")"#,
        r#"[1].map(x, x + 1).size() == 1 && type != "x""#,
        r#"fields.asil in ["C", "D"] || asil == "D""#,
        "latency_ms < 100.0",
        r#"reaches("11111111") || reaches("SYS-BRK-1")"#,
        r#"reaches("SYS-BRK-1", "refines")"#,
        r#"reached_by("SYS-BRK-1") || reached_by("R-1")"#,
        r#"related("SYS-BRK-1")"#,
        r#"links_to("refines") && !linked_from("verifies")"#,
        r#"linked_from("satisfies")"#,
        r#"reaches("nope")"#,
        "typ == 1",
        "title > 1",
        "1 + 1",
    ];
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let (_d, p) = project();
    let g = Arc::new(Graph::new(&p));
    let snaps: Vec<crate::api::Snapshot> =
        ["examples/brake", "examples/tractor", "examples/markdown"]
            .iter()
            .map(|e| crate::api::Snapshot::load(&top.join(e)).unwrap())
            .collect();
    let check = |what: &str, world: &World, k: usize, graph: &Arc<Graph>, queries: &[String]| {
        let n = world.member(k).unwrap().project.items.len();
        let all: Vec<usize> = (0..n).collect();
        let bare = World {
            queries: None,
            ids: world.ids.clone(),
            members: world.members.clone(),
            problems: world.problems.clone(),
            versions: world.versions.clone(),
            cross: world.cross,
        };
        for q in queries {
            let Ok(c) = Query::compile(q) else { continue };
            let full = c
                .filter_with(&bare, k, graph, &all, Given::Everything, None)
                .map(|f| f.0)
                .map_err(|e| e.message);
            for round in 0..2 {
                let kept = c.filter(world, k, graph, &all).map_err(|e| e.message);
                assert_eq!(kept, full, "{what} {k} {q} round {round}");
            }
        }
    };
    let mut queries: Vec<String> = corpus.iter().map(|q| q.to_string()).collect();
    check("project", &World::single(&p, &g), 0, &g, &queries);
    // Fields named as a variable is (`text`), and a multiple field left unset.
    let d = tempfile::tempdir().unwrap();
    std::fs::write(
            d.path().join("tyr-model.yaml"),
            "items:\n  - name: req\n    fields:\n      - {name: text, type: string}\n      - {name: tags, type: string, multiple: true}\n",
        )
        .unwrap();
    std::fs::write(
            d.path().join("r.md"),
            "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"req\" text=\"short\">\nOne\n</tyr-item>\n\
             <tyr-item id=\"55555555-5555-4555-8555-555555555555\" type=\"req\" tags=\"a, b\">\nTwo\n</tyr-item>\n",
        )
        .unwrap();
    let shadowed = Arc::new(Project::scan(Model::discover(d.path()).unwrap()));
    assert!(
        shadowed.diagnostics.is_empty(),
        "{:?}",
        shadowed.diagnostics
    );
    let sg = Arc::new(Graph::new(&shadowed));
    let named: Vec<String> = [
        r#"text == "short""#,
        r#"has(fields.text) && fields.text == "short""#,
        r#"text.contains("One")"#,
        "size(tags) == 0",
        r#""a" in tags || size(fields.tags) > 1"#,
        r#"title == "Two" && tags == []"#,
    ]
    .iter()
    .map(|q| q.to_string())
    .collect();
    check("shadowed", &World::single(&shadowed, &sg), 0, &sg, &named);
    for (snap, name) in snaps.iter().zip(["brake", "tractor", "markdown"]) {
        queries.extend(snap.project.queries.iter().map(|q| q.spec.q.clone()));
        let w = snap.world();
        for (k, m) in w.members.iter().enumerate() {
            if let Some(m) = m {
                check(name, &w, k, m.graph, &queries);
            }
        }
        // A list's rows, sorted and cut from what is kept: as sorted and cut from an
        // answer computed alone.
        let bare = World {
            queries: None,
            ids: w.ids.clone(),
            members: w.members.clone(),
            problems: w.problems.clone(),
            versions: w.versions.clone(),
            cross: w.cross,
        };
        for (k, m) in w.members.iter().enumerate() {
            let Some(m) = m else { continue };
            let project = (k > 0).then(|| w.ids[k].unwrap().to_string());
            for q in &queries {
                let Ok(c) = Query::compile(q) else { continue };
                let with_obsolete = crate::api::list::mentions_obsolete(q);
                let candidates: Vec<usize> = (0..m.project.items.len())
                    .filter(|&i| with_obsolete || !m.project.items[i].obsolete)
                    .collect();
                let found = c
                    .filter_with(&bare, k, m.graph, &candidates, Given::Everything, None)
                    .map(|f| f.0);
                for sort in [crate::refs::Sort::File, crate::refs::Sort::Key] {
                    for limit in [None, Some(0), Some(1), Some(3)] {
                        let spec = crate::refs::QuerySpec {
                            q: q.clone(),
                            project: project.clone(),
                            sort,
                            limit,
                            show: Default::default(),
                        };
                        let expected = found.as_ref().map(|f| {
                            let mut f = f.clone();
                            if sort == crate::refs::Sort::Key {
                                let key =
                                    |i: &usize| crate::refs::name(m.project, &m.project.items[*i]);
                                f.sort_by(|a, b| crate::refs::natural_cmp(&key(a), &key(b)));
                            }
                            f.truncate(limit.unwrap_or(usize::MAX));
                            f.into_iter()
                                .map(|item| ItemRef { project: k, item })
                                .collect::<Vec<_>>()
                        });
                        for round in 0..2 {
                            let rows = crate::refs::query_rows(&w, 0, &spec);
                            match (&rows, &expected) {
                                (Ok(r), Ok(e)) => {
                                    assert_eq!(r, e, "{name} {q} {spec:?} {round}")
                                }
                                (Err(crate::refs::QueryError::Invalid(a)), Err(b)) => {
                                    assert_eq!(a, &b.message, "{name} {q}")
                                }
                                _ => panic!("{name} {q} {spec:?}: {rows:?}"),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The items that `q` over project `k` of `snap` finds.
fn found(snap: &crate::api::Snapshot, k: usize, q: &str) -> Vec<usize> {
    let (w, q) = (snap.world(), Query::compile(q).unwrap());
    let m = w.member(k).unwrap();
    let all: Vec<usize> = (0..m.project.items.len()).collect();
    q.filter(&w, k, m.graph, &all).unwrap()
}

/// <tyr-item id="e4cf07b9-10d5-4420-b126-198d8f552e8b" type="unittest">
/// Queries that ask another project read the one copy the server holds: for four workspaces
/// that each ask it of one item of the product, tyr's functions and `doc` among what they
/// read, the allocations are as many with 16 times the items in the product and in the
/// three other projects.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[test]
fn projects_asking_a_product_copy_none_of_it() {
    use crate::api::shared::{Round, Shared};
    use crate::api::{Access, At, Workspace};
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let q = format!(
        "linked_from(\"uses\") || links_to(\"uses\") || reaches(\"{}\") || doc.dir == \"none\"",
        crate::growth::id_in(0, 3)
    );
    let asked = |n: usize| {
        crate::growth::with_projects(&top, (n, 3), "items:\n  - name: need\n", "");
        let main = top.join(n.to_string()).join("main");
        let shared = Arc::new(Shared::default());
        let round = Round::new(&shared);
        let open = || {
            let own = Default::default();
            Workspace::open_shared(At::In(&main), Access::ReadOnly, own, &round).unwrap()
        };
        let spaces: Vec<Workspace> = (0..4).map(|_| open()).collect();
        let q = Query::compile(&q).unwrap();
        let ((), made) = crate::alloc_count::allocations(|| {
            for ws in &spaces {
                let w = ws.snapshot().world();
                let m = w.member(1).unwrap();
                assert_eq!(m.project.items.len(), n);
                assert_eq!(q.filter(&w, 1, m.graph, &[0]).unwrap(), [0; 0]);
            }
        });
        // One copy of the product, and no other hold on it than theirs and the round's.
        let product = |ws: &Workspace| ws.snapshot().world().member(1).unwrap().project.clone();
        let one = product(&spaces[0]);
        assert!(spaces.iter().all(|ws| Arc::ptr_eq(&one, &product(ws))));
        assert_eq!(Arc::strong_count(&one), spaces.len() + 2);
        made
    };
    let (small, large) = (asked(20), asked(320));
    assert!(
        large < small + 40,
        "{small} allocations for 20 items, {large} for 320"
    );
}

/// <tyr-item id="1646e3f6-b4d9-499e-9174-a032984e9dd6" type="unittest">
/// A query answers from the state it is asked in: after another project changed on disk
/// (an item gone and the others in other places, a key changed, later a linked item gone) or
/// a link here was pointed elsewhere, the snapshot before goes on answering as it did, asked
/// before or not, and the new one answers as a fresh load; a project that no state holds is
/// freed, also when the files read back the same and what was found is kept.
/// <tyr-link type="verifies" target="01e7b1fa-8ce2-4e8d-9b7d-8002e8fed102"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_answers_from_the_state_it_is_asked_in() {
    use crate::api::{Snapshot, Workspace};
    use crate::disk::DiskState;
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let id = |n| crate::growth::id_in(0, n);
    let model = "items:\n  - name: need\nlinks:\n  - {name: uses, from: need, to: 'demo/p0:req'}\n";
    let need = |n: usize, to: usize| {
        format!(
            "<tyr-item id=\"ffff{n:04x}-0000-4000-8000-0000000000d1\" type=\"need\">\nN{n}\n<tyr-link type=\"uses\" project=\"demo/p0\" target=\"{}\"/>\n</tyr-item>\n",
            id(to)
        )
    };
    let text = need(1, 1) + &need(2, 2);
    let mut ws = crate::growth::with_projects(&top, (4, 1), model, &text).watched();
    ws.refresh().unwrap();
    let (main, file) = (top.join("4/main"), top.join("4/p0/r.md"));
    let queries = [
        "linked_from(\"uses\")",
        "reached_by(\"ffff0002\")",
        "related(\"ffff0001\")",
        "key == \"P0-2\"",
        "text.contains(\"R3\")",
    ];
    let answers = |s: &Snapshot| queries.map(|q| found(s, 1, q));
    let look = |ws: &mut Workspace, at: &mut DiskState| {
        let now = DiskState::walk(ws.snapshot());
        let changes = at.changes(&now);
        assert!(!changes.is_empty());
        ws.refresh_files(&now, &changes).unwrap();
        *at = now;
    };
    let mut at = DiskState::walk(ws.snapshot());
    let first = [vec![1, 2], vec![2], vec![1], vec![2], vec![3]];
    assert_eq!(answers(ws.snapshot()), first);
    // One that was asked, and one that was not.
    let (warm, before) = (
        ws.snapshot().clone(),
        std::fs::read_to_string(&file).unwrap(),
    );
    ws.refresh().unwrap();
    let cold = ws.snapshot().clone();

    // The first item goes, so that the others move up, and one has another key.
    let (_, rest) = before.split_once("</tyr-item>\n\n").unwrap();
    std::fs::write(&file, rest.replace("P0-2", "P0-22")).unwrap();
    look(&mut ws, &mut at);
    let then = [vec![0, 1], vec![1], vec![0], vec![], vec![2]];
    assert_eq!(answers(ws.snapshot()), then);
    assert_eq!(answers(&Snapshot::load(&main).unwrap()), then);
    assert_eq!(answers(&cold), first, "not asked before the change");
    assert_eq!(answers(&warm), first, "asked before the change");
    assert_eq!(answers(ws.snapshot()), then);

    // A write in the asking project: its links are others, the product is the same.
    std::fs::write(main.join("m.md"), need(1, 3) + &need(2, 2)).unwrap();
    let held = ws.snapshot().clone();
    look(&mut ws, &mut at);
    assert_eq!(
        answers(ws.snapshot()),
        [vec![1, 2], vec![1], vec![2], vec![], vec![2]]
    );
    assert_eq!(answers(&held), then);
    assert!(Arc::ptr_eq(
        held.world().member(1).unwrap().project,
        ws.snapshot().world().member(1).unwrap().project
    ));

    // Nothing holds a state but who asks it.
    let project = |s: &Snapshot| Arc::downgrade(s.world().member(1).unwrap().project);
    let gone = [project(&warm), project(&cold)];
    drop((warm, cold, held));
    assert!(gone.iter().all(|p| p.upgrade().is_none()));
    let (old, answered) = (project(ws.snapshot()), answers(ws.snapshot()));
    let text = std::fs::read_to_string(&file).unwrap();
    std::fs::remove_file(&file).unwrap();
    std::fs::write(&file, text).unwrap();
    let later = std::time::SystemTime::now() + std::time::Duration::from_secs(5);
    let f = std::fs::File::options().write(true).open(&file).unwrap();
    f.set_modified(later).unwrap();
    drop(f);
    let kept = ws.snapshot().memo.clone();
    look(&mut ws, &mut at);
    assert!(Arc::ptr_eq(&kept, &ws.snapshot().memo), "found anew");
    assert!(old.upgrade().is_none(), "kept with what was found in it");
    assert_eq!(answers(ws.snapshot()), answered);

    // An item that a link leads to goes.
    let text = std::fs::read_to_string(&file).unwrap();
    let mut items: Vec<&str> = text.split_inclusive("</tyr-item>\n\n").collect();
    items.remove(1);
    std::fs::write(&file, items.concat()).unwrap();
    let held = ws.snapshot().clone();
    look(&mut ws, &mut at);
    let last = [vec![1], vec![], vec![1], vec![], vec![1]];
    assert_eq!(answers(ws.snapshot()), last);
    assert_eq!(answers(&Snapshot::load(&main).unwrap()), last);
    assert_eq!(answers(&held), answered);
}

/// <tyr-item id="cdf4ef2f-06f8-4ee3-ae4d-6480e8327801" type="unittest">
/// The search box's syntax check, without the interpreter, accepts and refuses what
/// `Query::compile` does: for every query of these tests, the examples' documents and
/// the builder's help, and for invalid ones (parentheses, operators, literals, macros,
/// the optional syntax), so that a `cel` upgrade that changes its hidden parser fails
/// here.
/// <tyr-link type="verifies" target="5c15c6d9-0cd8-4ef5-8d5b-8417a7a8b1fd"></tyr-link>
/// </tyr-item>
#[test]
fn syntax_check_agrees_with_compile() {
    let valid = [
        r#"type == "sw""#,
        r#"asil in ["C", "D"]"#,
        "has(fields.prio) && prio >= 3",
        r#"data.contains("Log") || text.contains("pedal")"#,
        r#"id.startsWith("1") || file.endsWith(".md") && line > 3"#,
        "obsolete",
        "!obsolete && size(links) > 0",
        r#"links.exists(l, l.type == "refines")"#,
        r#"links.all(l, l.type != "x") && links.exists_one(l, true)"#,
        r#"[1].map(x, x + 1).size() == 1 && [2].filter(y, y > 1) == []"#,
        "[1, 2].map(x, x > 1, x * 2)",
        "latency_ms < 100.0 && prio % 2 == 1 && -prio < 0",
        r#"reaches("SYS-BRK-1", "refines") || reached_by("R-1")"#,
        r#"links_to("refines") && !linked_from("verifies")"#,
        "a ? b : c ? d : e",
        "{\"k\": 1, 2: [3u, 4.5e-1, 0x1F]}.size() > 0",
        "r'raw \\d' == R\"x\" && b'\\x00' != b\"\"",
        "'''three\nlines''' + \"\"\"more\"\"\"",
        "\"\\u00e5\\n\\t\\\"\" == 'å'",
        "a.?b == optional.none() && a[?0].hasValue() && [?x, 1] == [] && {?\"k\": v} == {}",
        "[1, 2,] == [1, 2] && {1: 2,} == {1: 2}",
        "!!a && --1 == 1",
        "null == null && true != false",
        "a.b[0][\"c\"]",
        "Msg{field: 1}",
        ".a.b == 1",
        "typ == 1",
        "1 + 1",
        // Not a macro's arity: an ordinary call, refused only when run.
        "has(a.b, c) || [1].map(x) || [1].filter(x, y, z, w)",
    ];
    let invalid = [
        "",
        "   ",
        "type ==",
        "(a",
        "a)",
        "((a) && b",
        "[1, 2",
        "{1: 2",
        "a &&",
        "|| a",
        "a ||| b",
        "1 +",
        "a == == b",
        "a ? b",
        "a ? b :",
        "a.b.",
        "a..b",
        "a.",
        "!",
        "-",
        "a in",
        "1e",
        "0x",
        "1..2",
        "\"unterminated",
        "'single",
        "'''open",
        "'\\q'",
        "\"\\u12\"",
        "b'\\u00e5'",
        "r\"a\" \"b\"",
        "a b",
        "in",
        "a.in",
        "f(,)",
        "x.y(",
        "f(a, b,)",
        "x.y.z(1)(2)",
        "has(a)",
        "[1].all(1, true)",
        "[1].exists(x.y, true)",
        "a.?",
        "a[?]",
        "a.`b`",
        "a = b",
        "a & b",
        "a | b",
        "a ++ b",
        "1 +* 2",
        "#",
        "@a",
        "a;b",
    ];
    let mut queries: Vec<String> = valid
        .iter()
        .chain(&invalid)
        .map(|q| q.to_string())
        .collect();
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for e in ["examples/brake", "examples/tractor", "examples/markdown"] {
        let snap = crate::api::Snapshot::load(&top.join(e)).unwrap();
        queries.extend(snap.project.queries.iter().map(|q| q.spec.q.clone()));
        let cat = crate::query_builder::Catalog::from_model(&snap.project.model, false);
        let help = crate::query_builder::help(&cat);
        let examples = help.into_iter().find(|s| s.title == "Examples").unwrap();
        queries.extend(examples.lines.into_iter().map(|(q, _)| q));
    }
    // The known differences: an empty list or map written with a comma, which
    // ANTLR's grammar allows and the Pratt parser refuses, and nesting deeper than
    // ANTLR's limit (about 96), which only the Pratt parser accepts. Listed, so that
    // a cel release that changes them shows here too.
    // ANTLR's recursion on deep nesting needs more stack than a test thread has in
    // a debug build.
    let deep = |d: usize| format!("{}a{}", "(".repeat(d), ")".repeat(d));
    std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let known = [
                ("[,]".to_string(), true),
                ("{,}".to_string(), true),
                (deep(100), false),
            ];
            for (q, compiles) in &known {
                assert_eq!(Query::compile(q).is_ok(), *compiles, "{q:?}");
                assert_eq!(check_syntax(q).is_ok(), !compiles, "{q:?}");
            }
            let q = deep(90);
            assert!(Query::compile(&q).is_ok() && check_syntax(&q).is_ok());
        })
        .unwrap()
        .join()
        .unwrap();
    let differ: Vec<String> = queries
        .iter()
        .filter(|q| check_syntax(q).is_ok() != Query::compile(q).is_ok())
        .map(|q| format!("{q:?}: compiles {}", Query::compile(q).is_ok()))
        .collect();
    assert!(differ.is_empty(), "{differ:#?}");
    // Not vacuous: each list is what it says.
    for q in valid {
        assert!(check_syntax(q).is_ok(), "{q:?}");
    }
    for q in invalid {
        let e = check_syntax(q).unwrap_err();
        assert_eq!(e.kind, crate::ErrorKind::InvalidInput, "{q:?}");
        assert!(e.message.starts_with("invalid query: "), "{q:?}: {e}");
    }
}
