//! Tests of comparisons by order.

use crate::api::coverage::{CoverageArgs, run as coverage};
use crate::api::list::{ListArgs, list};
use crate::api::{Access, Workspace};
use crate::query::{Fields, Query, ValueExpr};

const FIELDS: &str = concat!(
    "files:\n  - {name: markdown, tags: hidden}\n",
    "field_types:\n",
    "  - {name: level, type: enum, values: [low, medium, high], labels: {high: The most}}\n",
    "  - {name: back, type: enum, values: [high, medium, low]}\n",
    "items:\n  - name: req\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: asil, type: level}\n",
    "      - {name: sil, type: level}\n",
    "      - {name: other, type: back}\n",
    "      - {name: n, type: int}\n",
    "      - {name: yes, type: bool}\n",
    "      - {name: word, type: string}\n",
    "      - {name: ls, type: level, multiple: true}\n",
    "      - {name: text, type: level}\n",
    "      - {name: rank, derive: '{asil >= \"medium\" ? \"much\" : \"little\"}'}\n",
);

const REST: &str = concat!(
    "  - name: turned\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: asil, type: back}\n",
    "  - name: free\n    fields:\n",
    "      - {name: key, type: string, unique: true}\n",
    "      - {name: asil, type: string}\n",
    "  - name: none\n    fields: [{name: key, type: string, unique: true}]\n",
    "documents:\n  fields:\n    - {name: state, type: level}\n",
);

fn item(n: usize, ty: &str, key: &str, more: &str) -> String {
    format!(
        "<tyr-item id=\"{n:08x}-0000-4000-8000-000000000000\" type=\"{ty}\" key=\"{key}\"{more}>\nT.\n</tyr-item>\n\n"
    )
}

fn open(files: &[(&str, &str)]) -> (tempfile::TempDir, Workspace) {
    let d = tempfile::tempdir().unwrap();
    for (file, text) in files {
        std::fs::write(d.path().join(file), text).unwrap();
    }
    let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
    (d, ws)
}

/// L, M, H: requirements of each level; O: one whose level the list lacks; U: without one.
fn project(rest: &str, more: &str) -> (tempfile::TempDir, Workspace) {
    let mut text = String::from("<tyr-doc state=\"high\"/>\n\n");
    for (n, (key, v)) in [("L", "low"), ("M", "medium"), ("H", "high"), ("O", "odd")]
        .into_iter()
        .enumerate()
    {
        let more = format!(
            " asil=\"{v}\" sil=\"medium\" other=\"low\" word=\"medium\" n=\"3\" text=\"{v}\" ls=\"low, {v}\""
        );
        text.push_str(&item(n + 1, "req", key, &more));
    }
    text.push_str(&item(5, "req", "U", " n=\"1\""));
    text.push_str(more);
    open(&[
        ("tyr-model.yaml", &(FIELDS.to_string() + rest)),
        ("r.md", &text),
    ])
}

fn found(ws: &Workspace, q: &str, docs: bool) -> Result<String, String> {
    let args = ListArgs {
        query: Some(q.into()),
        types: docs.then(|| "tyr-doc".to_string()).into_iter().collect(),
        ..Default::default()
    };
    let r = list(ws, &args).map_err(|e| e.message)?;
    let keys = r.items.into_iter().filter_map(|i| i.summary.key);
    Ok(keys.collect::<Vec<_>>().join(" "))
}

/// <tyr-item id="56622e75-bb2b-4a10-998d-79ef313109d5" type="unittest">
/// `<`, `<=`, `>` and `>=` follow the order of the model's list, whichever side the field is on
/// and however it is read: by name, in `fields`, of the document or a document listed, through a
/// macro, `filter`, an index, `? :` and `orValue`, a field named as a variable too, and of two
/// fields with one list. A value the list lacks and a missing one match neither the comparison
/// nor its negation. What makes a text or a number of the value is compared as that.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn values_follow_the_list() {
    let (_d, ws) = project(
        "documents:\n  fields:\n    - {name: state, type: level}\n",
        "",
    );
    for (q, want) in [
        ("asil >= \"medium\"", "M H"),
        ("asil > \"medium\"", "H"),
        ("asil <= \"medium\"", "L M"),
        ("asil < \"medium\"", "L"),
        ("\"medium\" < asil", "H"),
        ("!(asil < \"medium\")", "M H"),
        ("!(asil >= \"medium\")", "L"),
        ("asil < \"high\" || asil >= \"high\"", "L M H"),
        ("fields.asil > \"low\" && has(fields.asil)", "M H"),
        ("fields[\"asil\"] > \"low\"", "M H"),
        ("(asil > \"low\") == true", "M H"),
        ("text > \"medium\"", "H"),
        ("asil > sil", "H"),
        ("asil > word", "H"),
        ("ls.exists(m, m >= \"high\")", "H"),
        ("ls.all(m, m < \"high\") && size(ls) > 0", "L M"),
        ("ls.filter(m, m != \"low\").exists(m, m < \"high\")", "M"),
        ("ls.filter(m, m > \"low\").size() == 1", "M H"),
        ("ls.map(m, m).exists(m, m >= \"high\")", "H"),
        ("ls[1] > \"low\"", "M H"),
        ("[asil, sil].exists(x, x > \"medium\")", "H"),
        ("(ls + [asil]).exists(x, x > \"medium\")", "H"),
        ("[\"high\"].exists(x, asil < x)", "L M"),
        ("(has(fields.asil) ? asil : \"high\") >= \"high\"", "H U"),
        ("fields.?asil.orValue(\"high\") >= \"high\"", "H U"),
        ("fields[?\"asil\"].orValue(\"high\") >= \"high\"", "H U"),
        ("doc.state > \"medium\"", "L M H O U"),
        ("doc.fields.state <= \"medium\"", ""),
        ("dyn(asil) > \"medium\"", "H"),
        ("string(asil) > \"medium\"", "H"),
        ("optional.of(asil).value() > \"medium\"", "H"),
        ("[[asil]].exists(l, l[0] > \"medium\")", "H"),
        ("[ls, ls].exists(l, l.exists(m, m > \"medium\"))", "H"),
        ("fields[\"n\" + \"\"] > 2", "L M H O"),
        ("links.exists(l, l.target > \"a\")", ""),
        // Text and numbers, as ever.
        ("asil.size() > 3", "M H"),
        ("asil + \"x\" > \"m\"", "M O"),
        ("n > 2", "L M H O"),
        ("word > \"high\"", "L M H O"),
    ] {
        assert_eq!(found(&ws, q, false).as_deref(), Ok(want), "{q}");
    }
    for (q, want) in [
        ("state > \"medium\"", "r.md"),
        ("fields.state > \"medium\"", "r.md"),
        ("state < \"high\"", ""),
    ] {
        assert_eq!(found(&ws, q, true).as_deref(), Ok(want), "{q}");
    }
}

/// <tyr-item id="58d231cd-6041-4f05-b201-44a661ca1291" type="unittest">
/// A comparison by order that no type can answer is refused with what to write, never answered
/// with nothing or everything: a text the list lacks, also one the items still have, the empty
/// text and a label; a number, `true` and `null`; a field with another list, or of numbers.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn what_has_no_place_is_refused() {
    let (_d, ws) = project(
        "documents:\n  fields:\n    - {name: state, type: level}\n",
        "",
    );
    for (q, want) in [
        (
            "asil > \"hihg\"",
            "'hihg' is no value of asil (low, medium, high); did you mean 'high'?",
        ),
        (
            "asil > \"odd\"",
            "'odd' is no value of asil (low, medium, high)",
        ),
        (
            "!(\"odd\" <= asil)",
            "'odd' is no value of asil (low, medium, high)",
        ),
        (
            "asil < \"The most\"",
            "'The most' is no value of asil: use 'high' (shown as The most)",
        ),
        (
            "asil > \"\"",
            "'' is no value of asil (low, medium, high); to ask for a value: has(fields.asil)",
        ),
        (
            "ls.exists(m, m > \"odd\")",
            "'odd' is no value of ls (low, medium, high)",
        ),
        (
            "(has(fields.asil) ? asil : \"no\") > \"low\"",
            "'no' is no value of asil (low, medium, high)",
        ),
        (
            "doc.state > \"odd\"",
            "'odd' is no value of doc.state (low, medium, high)",
        ),
        (
            "asil > 3",
            "asil is one of the texts low, medium, high, never 3",
        ),
        (
            "asil < true",
            "asil is one of the texts low, medium, high, never true",
        ),
        (
            "asil > null",
            "asil is one of the texts low, medium, high, and null comes neither before nor after them; to ask for a value: has(fields.asil)",
        ),
        (
            "asil > other",
            "asil (low, medium, high) and other (high, medium, low) have no common order: their values are not the same list",
        ),
        (
            "(ls + [other]).exists(x, x > \"low\")",
            "ls (low, medium, high) and other (high, medium, low) have no common order: their values are not the same list",
        ),
        (
            "asil > n",
            "asil is one of the texts low, medium, high, n a number: neither comes before the other",
        ),
        (
            "yes < asil",
            "asil is one of the texts low, medium, high, yes true or false: neither comes before the other",
        ),
    ] {
        assert_eq!(found(&ws, q, false), Err(want.to_string()), "{q}");
    }
    for q in [
        "{\"a\": asil}.a > \"low\"",
        "{\"a\": asil}[\"a\"] > \"low\"",
        "[fields].exists(f, f.asil > \"low\")",
        "[fields].exists(f, f[\"asil\"] > \"low\")",
    ] {
        let e = found(&ws, q, false).unwrap_err();
        assert!(e.contains("write asil itself on a side"), "{q}: {e}");
    }
    for q in [
        "[\"asil\"].exists(f, fields[f] > \"low\")",
        "[\"state\"].exists(f, doc[f] > \"low\")",
        "[\"state\"].exists(f, doc.fields[f] > \"low\")",
    ] {
        let e = found(&ws, q, false).unwrap_err();
        assert!(e.ends_with("name the field"), "{q}: {e}");
    }
    // An equality still finds the items that have a value the model lacks.
    assert_eq!(found(&ws, "asil == \"odd\"", false).as_deref(), Ok("O"));
}

/// <tyr-item id="86379c13-d351-4bce-beac-1fc785e37823" type="unittest">
/// Each item is judged by the list of its own type: one turned round, one that is text, and none
/// where the type does not define the field the item has all the same. A value that one type's
/// list lacks matches nothing there, nor does its negation.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn each_type_has_its_own_order() {
    let more = item(11, "turned", "TL", " asil=\"low\"")
        + &item(12, "turned", "TH", " asil=\"high\"")
        + &item(13, "free", "FL", " asil=\"low\"")
        + &item(14, "free", "FH", " asil=\"high\"")
        + &item(15, "none", "NH", " asil=\"high\"");
    let (_d, ws) = project(REST, &more);
    for (q, want) in [
        ("asil > \"medium\"", "H TL"),
        ("asil < \"medium\"", "L TH FL FH"),
        // Free text takes any value; neither list has it.
        ("asil > \"k\"", "FL"),
        ("!(asil > \"k\")", "FH"),
        // A value chosen by the type.
        (
            "asil > (type == \"turned\" ? \"medium\" : \"low\")",
            "M H TL",
        ),
    ] {
        assert_eq!(found(&ws, q, false).as_deref(), Ok(want), "{q}");
    }
}

/// <tyr-item id="19725d96-60ab-43b2-9a79-6e4bb94efda9" type="unittest">
/// The items of a listed project are ordered by its own model's list, those of the opened one by
/// its own, asked by the same query.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn each_project_has_its_own_order() {
    let d = tempfile::tempdir().unwrap();
    for (dir, id, values, n) in [
        (
            "a",
            "x/a\nexternals: [{id: x/b, path: ../b}]",
            "low, high",
            1,
        ),
        ("b", "x/b", "high, low", 3),
    ] {
        let at = d.path().join(dir);
        std::fs::create_dir(&at).unwrap();
        let model = format!(
            "id: {id}\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: req\n    fields:\n      - {{name: key, type: string, unique: true}}\n      - {{name: asil, type: {{type: enum, values: [{values}]}}}}\n"
        );
        std::fs::write(at.join("tyr-model.yaml"), model).unwrap();
        let text =
            item(n, "req", "L", " asil=\"low\"") + &item(n + 1, "req", "H", " asil=\"high\"");
        std::fs::write(at.join("r.md"), text).unwrap();
    }
    let ws = Workspace::open(&d.path().join("a"), Access::ReadOnly).unwrap();
    let snap = ws.snapshot();
    let world = snap.world();
    let q = Query::compile("asil > \"low\" || asil < \"low\"").unwrap();
    assert!(q.refusal_over(&world, &[0, 1], false).is_none());
    let found = |q: &str, k: usize| {
        let m = world.member(k).unwrap();
        let q = Query::compile(q).unwrap();
        q.filter(&world, k, m.graph, &[0, 1]).unwrap()
    };
    assert_eq!(found("asil > \"low\"", 0), [1]);
    assert_eq!(found("asil > \"low\"", 1), [] as [usize; 0]);
    assert_eq!(found("asil < \"low\"", 0), [] as [usize; 0]);
    assert_eq!(found("asil < \"low\"", 1), [1]);
}

/// <tyr-item id="f1e374c3-1652-4781-a0d8-489f0339a8d1" type="unittest">
/// An exception by order excuses by the model's list, never an item whose value the list lacks,
/// also where it is negated, and the query given for the uncovered items finds every one of them,
/// also of a type whose list lacks the value the exception names. One that no type can answer is
/// refused when the model is read, or reported and then excuses nothing.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// <tyr-link type="verifies" target="0c8b0838-a380-405e-8246-924c98c1b538"></tyr-link>
/// </tyr-item>
#[test]
fn an_exception_by_order() {
    let open_with = |rule: &str| {
        let model = format!(
            concat!(
                "files:\n  - {{name: markdown, tags: hidden}}\nitems:\n",
                "  - name: req\n    fields:\n",
                "      - {{name: key, type: string, unique: true}}\n",
                "      - {{name: status, type: {{type: enum, values: [draft, review, approved]}}}}\n",
                "      - {{name: was, type: {{type: enum, values: [new, old]}}}}\n",
                "      - {{name: kinds, type: {{type: enum, values: [b, a]}}, multiple: true}}\n",
                "  - name: note\n    fields:\n",
                "      - {{name: key, type: string, unique: true}}\n",
                "      - {{name: status, type: {{type: enum, values: [draft, final]}}}}\n",
                "  - name: test\n",
                "links:\n  - name: verifies\n    from: test\n    to: [req, note]\n",
                "    require_incoming:\n      except:\n        - {{items: '{}', reason: Later.}}\n",
            ),
            rule
        );
        let text = item(1, "req", "D", " status=\"draft\" kinds=\"b\"")
            + &item(2, "req", "R", " status=\"review\" kinds=\"b, a\"")
            + &item(3, "req", "A", " status=\"approved\" kinds=\"a\"")
            + &item(4, "req", "O", " status=\"agreed\" kinds=\"b\"")
            + &item(5, "req", "U", "")
            + &item(6, "note", "ND", " status=\"draft\"")
            + &item(7, "note", "NF", " status=\"final\"");
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        std::fs::write(d.path().join("r.md"), text).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly);
        (d, ws)
    };
    for (rule, uncovered) in [
        ("status <= \"draft\"", "R A O U NF"),
        ("!(status > \"draft\")", "R A O U NF"),
        ("status < \"approved\"", "A O U ND NF"),
        ("kinds.exists(k, k > \"b\")", "D O U ND NF"),
        ("kinds.all(k, k <= \"b\")", "R A U ND NF"),
    ] {
        let (_d, ws) = open_with(rule);
        let ws = ws.unwrap();
        let r = coverage(&ws, &CoverageArgs::default()).unwrap();
        let r = serde_json::to_value(&r.rules[0]).unwrap();
        let keys: Vec<&str> = (r["uncovered"].as_array().unwrap().iter())
            .map(|i| i["key"].as_str().unwrap())
            .collect();
        assert_eq!(keys.join(" "), uncovered, "{rule}");
        let q = r["uncovered_query"].as_str().unwrap();
        assert_eq!(
            found(&ws, q, false).as_deref(),
            Ok(uncovered),
            "{rule}: {q}"
        );
    }
    for rule in [
        "{\"a\": status}.a <= \"draft\"",
        "[\"status\"].exists(f, fields[f] <= \"draft\")",
    ] {
        let ws = open_with(rule).1.unwrap();
        let r = coverage(&ws, &CoverageArgs::default()).unwrap();
        assert_eq!(r.rules[0].uncovered.len(), 7, "{rule}");
    }
    // A value that only the other type has, chosen by the type.
    let (_d, ws) = open_with("status >= (type == \"req\" ? \"approved\" : \"final\")");
    let r = coverage(&ws.unwrap(), &CoverageArgs::default()).unwrap();
    assert_eq!(r.rules[0].uncovered.len(), 5);
    let refused = open_with("status <= \"drfat\"").1.err().unwrap();
    let why = "'drfat' is no value of status (draft, review, approved); did you mean 'draft'?";
    assert!(refused.message.contains(why), "{}", refused.message);
    let (_d, ws) = open_with("status <= was");
    let mut ws = ws.unwrap();
    let r = coverage(&ws, &CoverageArgs::default()).unwrap();
    assert_eq!(r.rules[0].covered + r.rules[0].uncovered.len(), 7);
    let check = crate::api::check::run(&mut ws, &Default::default()).unwrap();
    let said = serde_json::to_string(&check).unwrap();
    assert!(
        said.contains("invalid-query") && said.contains("no common order"),
        "{said}"
    );
}

/// <tyr-item id="249ee8df-4663-4c88-b157-0955a80c1abb" type="unittest">
/// An expression over a run's source orders an enum field by the list of the source's own type,
/// holds for none whose value the list lacks, and is refused where no source type can answer it.
/// The CEL of a derived field orders by the list too, and a value it lacks refuses the model.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn sources_and_derived_fields() {
    let model = |values: &str| {
        let text = FIELDS.to_string()
            + "event_sources:\n  - {name: run, fields: [{name: stage, type: level}, {name: text, type: level}]}\n"
            + "  - {name: turned, fields: [{name: stage, type: back}]}\n";
        let root = std::path::Path::new("/proj");
        let text = text.replace("\"medium\" ?", values);
        crate::model::Model::from_str(&text, root, &root.join("tyr-model.yaml"))
    };
    let m = model("\"medium\" ?").unwrap();
    let holds = |n: usize, x: &str, v: &str| {
        let own = &m.event_sources[n].fields;
        let e = ValueExpr::compile(x, false)
            .unwrap()
            .over(Fields { own, doc: &[] }, &[]);
        e.eval(&|_| Some(v.into())).unwrap() == Some(true.into())
    };
    for (n, v, want) in [
        (0, "low", false),
        (0, "high", true),
        (0, "odd", false),
        (1, "low", true),
        (1, "high", false),
    ] {
        assert_eq!(holds(n, "stage > \"medium\"", v), want, "{n} {v}");
    }
    assert!(!holds(0, "!(stage > \"medium\")", "odd"));
    // A source's field may have the name of an item's variable.
    assert!(holds(0, "text > \"medium\"", "high"));
    let sources: Vec<_> = m.event_sources.iter().collect();
    let mistake = |x: &str| {
        let e = ValueExpr::compile(x, false).unwrap();
        e.source_mistake(&sources)
    };
    assert_eq!(mistake("stage > \"medium\""), None);
    assert_eq!(
        mistake("stage > \"odd\"").as_deref(),
        Some("'odd' is no value of stage (low, medium, high)")
    );
    // `has(fields.stage)` is for queries only.
    assert_eq!(
        mistake("stage > \"\"").as_deref(),
        Some("'' is no value of stage (low, medium, high)")
    );

    let (_d, ws) = project("", "");
    assert_eq!(found(&ws, "rank == \"much\"", false).as_deref(), Ok("M H"));
    assert_eq!(found(&ws, "rank == \"little\"", false).as_deref(), Ok("L"));
    let e = model("\"odd\" ?").err().unwrap();
    assert!(
        e.message
            .contains("'odd' is no value of asil (low, medium, high)"),
        "{}",
        e.message
    );
}

/// <tyr-item id="ab1bbc89-05c1-4883-8d69-58319c00d53a" type="unittest">
/// A query is made ready for the order of the values once for each type, not for each item.
/// <tyr-link type="verifies" target="2ac49fac-dd7d-4a93-b50f-d23d81b6cc5b"></tyr-link>
/// </tyr-item>
#[test]
fn made_ready_once_for_a_type() {
    let steps = |n: usize, q: &str| {
        let more: String = (100..100 + n)
            .map(|i| item(i, "req", &format!("X{i}"), " asil=\"high\""))
            .collect();
        let (_d, ws) = project("", &more);
        let snap = ws.snapshot();
        let world = snap.world();
        let m = world.member(0).unwrap();
        let all: Vec<usize> = (0..m.project.items.len()).collect();
        let q = Query::compile(q).unwrap();
        crate::growth::steps(|| q.filter(&world, 0, m.graph, &all).unwrap()).1
    };
    for n in [5, 50] {
        let equal = steps(n, "asil == \"high\"");
        assert_eq!(steps(n, "asil >= \"high\""), equal + 1);
    }
}
