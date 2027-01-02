//! The tests of `api/check.rs`.

use super::*;
use crate::api::Access;

/// <tyr-item id="65f30c51-216d-46a6-8824-14bbfd078673" type="unittest">
/// The hint after suspect links names up to three items whose trace to look at, and of
/// more the first three and how many there are besides.
/// <tyr-link type="verifies" target="c33ef0d1-5b0a-4dcb-8172-ee42547cc84e"></tyr-link>
/// </tyr-item>
#[test]
fn suspect_hint_names_three_items() {
    let hint = |n: usize| {
        let all: Vec<Diagnostic> = (1..=n)
            .map(|i| Diagnostic {
                item: Some(format!("SW-{i}")),
                file: "a.md".into(),
                line: i,
                col: 1,
                severity: Severity::Warning,
                code: crate::diagnostic::Code::SuspectLink,
                message: String::new(),
            })
            .collect();
        let text = suspect_hint(&all).unwrap_or_default();
        text.split_once(" (").map_or("", |(_, t)| t).to_string()
    };
    assert_eq!(hint(0), "");
    assert_eq!(hint(1), "`tyr trace SW-1 --down`)");
    assert_eq!(hint(2), "`tyr trace KEY --down` for SW-1, SW-2)");
    assert_eq!(hint(3), "`tyr trace KEY --down` for SW-1, SW-2, SW-3)");
    assert_eq!(
        hint(5),
        "`tyr trace KEY --down`, for SW-1, SW-2, SW-3 and 2 more)"
    );
}

/// `name_items` as it was: each diagnostic looked up among every item.
fn name_items_quadratic(ws: &Workspace, diagnostics: &mut [Diagnostic]) {
    let items = &ws.project().items;
    for d in diagnostics.iter_mut().filter(|d| d.item.is_none()) {
        let found = items
            .iter()
            .enumerate()
            .filter(|(_, it)| it.file == d.file && it.line <= d.line && d.line <= it.end_line)
            .max_by_key(|(_, it)| it.line);
        if let Some((i, it)) = found {
            let s = ws.summary(i);
            let key = s.key.filter(|k| {
                (ws.graph().unique_values.get(k)).is_none_or(|v| v.len() < 2) || it.id.is_empty()
            });
            d.item = match (key, it.id.is_empty()) {
                (Some(k), _) => Some(k),
                (None, false) => Some(s.short_id),
                (None, true) if s.title.is_empty() => None,
                (None, true) if s.title.chars().count() > 40 => Some(format!(
                    "\"{}…\"",
                    s.title.chars().take(39).collect::<String>().trim_end()
                )),
                (None, true) => Some(format!("\"{}\"", s.title)),
            };
        }
    }
}

/// <tyr-item id="2888e084-f45a-473c-b2f5-8066e6dcb6bf" type="unittest">
/// A diagnostic is named by the item it is in, looked up among its file's items only
/// (by bisection on their lines), as it was named by a look among all items: on every
/// line of a file with two items starting on one line (the later named), an item read
/// into one missing its closing tag, and an item without an id, and on every line of
/// the brake example.
/// <tyr-link type="verifies" target="66eb2c29-42bc-4c9d-aa12-cce7533fd90a"></tyr-link>
/// </tyr-item>
#[test]
fn items_are_named_as_before() {
    let d = tempfile::tempdir().unwrap();
    std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
    let text = concat!(
        "# A\n\n",
        "<tyr-item id=\"11111111-1111-4111-8111-111111111111\" type=\"req\">One.</tyr-item> ",
        "<tyr-item id=\"22222222-2222-4222-8222-222222222222\" type=\"req\">Two.</tyr-item>\n\n",
        "<tyr-item id=\"44444444-4444-4444-8444-444444444444\" type=\"req\">\n",
        "Outer, not closed.\n\n",
        "<tyr-item id=\"33333333-3333-4333-8333-333333333333\" type=\"req\">\n",
        "Inner <tyr-ref target=\"nope\"/>.\n",
        "</tyr-item>\n\n",
        "<tyr-item type=\"req\">\n### Untitled one\n</tyr-item>\n",
    );
    std::fs::write(d.path().join("a.md"), text).unwrap();
    std::fs::write(d.path().join("b.md"), text.replace("1111", "5555")).unwrap();
    let brake = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake");
    for root in [d.path(), brake.as_path()] {
        let ws = Workspace::open(root, Access::ReadOnly).unwrap();
        let p = ws.project();
        let mut diags = crate::check::check(&ws.snapshot().world());
        for f in p.documents() {
            let lines = std::fs::read_to_string(p.model.root.join(f))
                .unwrap()
                .lines()
                .count();
            for line in 0..=lines + 1 {
                diags.push(Diagnostic {
                    file: f.to_string(),
                    line,
                    col: 1,
                    severity: Severity::Warning,
                    code: crate::diagnostic::Code::Placeholder,
                    message: String::new(),
                    item: None,
                });
            }
        }
        let mut old = diags.clone();
        name_items_quadratic(&ws, &mut old);
        name_items(ws.snapshot(), &mut diags);
        let names = |v: &[Diagnostic]| -> Vec<(String, usize, Option<String>)> {
            v.iter()
                .map(|d| (d.file.clone(), d.line, d.item.clone()))
                .collect()
        };
        assert_eq!(names(&diags), names(&old));
        if root == d.path() {
            // The tie: the later of the two items on line 3.
            let at = |l: usize| diags.iter().find(|d| d.file == "a.md" && d.line == l);
            assert_eq!(at(3).unwrap().item.as_deref(), Some("22222222"));
            // The item missing its closing tag holds the next one.
            assert_eq!(at(9).unwrap().item.as_deref(), Some("44444444"));
            assert_eq!(at(14).unwrap().item.as_deref(), Some("\"Untitled one\""));
        }
    }
}

/// <tyr-item id="b9999d34-133f-44cf-82ef-fce6c48eca65" type="unittest">
/// Naming the item of a diagnostic on every item of one file of 8,000 items takes less
/// than 64 times the steps and allocations of one of 500 (quadratic: 256 times): each
/// is found by bisection, not by a look at every item of the file.
/// <tyr-link type="verifies" target="ac5a56d5-e712-4075-9e4d-5cb8f75802cb"></tyr-link>
/// </tyr-item>
#[test]
fn naming_items_grows_linearly() {
    let setup = |n: usize| {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("tyr-model.yaml"), "items:\n  - name: req\n").unwrap();
        let text: String = (0..n)
            .map(|k| format!("<tyr-item id=\"{k:08x}-1111-4111-8111-111111111111\" type=\"req\">\nItem {k}.\n</tyr-item>\n\n"))
            .collect();
        std::fs::write(d.path().join("a.md"), text).unwrap();
        let ws = Workspace::open(d.path(), Access::ReadOnly).unwrap();
        let diags: Vec<Diagnostic> = (ws.project().items.iter())
            .map(|it| Diagnostic {
                file: "a.md".into(),
                line: it.line + 1,
                col: 1,
                severity: Severity::Warning,
                code: crate::diagnostic::Code::Placeholder,
                message: String::new(),
                item: None,
            })
            .collect();
        assert_eq!(diags.len(), n);
        (d, ws, diags)
    };
    let (small, large) = (setup(500), setup(8000));
    let name = |(_, ws, diags): &(tempfile::TempDir, Workspace, Vec<Diagnostic>)| {
        let mut diags = diags.clone();
        name_items(ws.snapshot(), &mut diags);
        assert!(diags.iter().all(|d| d.item.is_some()));
    };
    let g = crate::growth::growth(500, || name(&small), || name(&large));
    assert!(g.ratio() < crate::growth::LIMIT, "{g}");
}

/// `diagnostics` as it was, without the snapshot's check: a check of its own each call.
fn diagnostics_fresh(
    ws: &Workspace,
    scope: &Scope,
    strict: bool,
    require_externals: bool,
) -> Vec<Diagnostic> {
    let mut diagnostics = crate::check::check(&ws.snapshot().world());
    if require_externals {
        for d in &mut diagnostics {
            if is_external(d.code) {
                d.severity = Severity::Error;
            }
        }
    }
    if strict {
        for d in &mut diagnostics {
            if d.code == crate::diagnostic::Code::Placeholder {
                d.severity = Severity::Error;
            }
        }
        diagnostics.extend(crate::check::strict(ws.project()));
        crate::diagnostic::sort_diagnostics(&mut diagnostics);
    }
    let model = &ws.project().model;
    let model_file = model.rel_path(&model.model_path);
    diagnostics.retain(|d| scope.contains(&d.file) || d.file == model_file);
    name_items_quadratic(ws, &mut diagnostics);
    diagnostics.extend(no_items(ws.project(), scope));
    crate::diagnostic::sort_diagnostics(&mut diagnostics);
    diagnostics
}

/// Every flag pair and three scopes (all, one file, one directory) of `ws`, compared
/// with a check of a fresh workspace of its own; how many diagnostics in all.
pub(crate) fn assert_as_fresh(ws: &Workspace, what: &str) -> usize {
    let root = ws.project().model.root.clone();
    let fresh = Workspace::open_with(&root, Access::ReadOnly, ws.locations().clone()).unwrap();
    let file = ws.project().documents().find(|f| f.contains('/'));
    let mut scopes = vec![Vec::new()];
    if let Some(f) = file {
        scopes.push(vec![f.to_string()]);
        scopes.push(vec![f.rsplit_once('/').unwrap().0.to_string()]);
    }
    for paths in &scopes {
        let scope = Scope::resolve(ws, paths).unwrap();
        for (strict, ext) in [(false, false), (true, false), (false, true), (true, true)] {
            assert_eq!(
                diagnostics(ws, &scope, strict, ext),
                diagnostics_fresh(&fresh, &scope, strict, ext),
                "{what}: {paths:?} strict {strict} require_externals {ext}"
            );
        }
    }
    diagnostics(ws, &Scope::resolve(ws, &[]).unwrap(), true, true).len()
}

/// The brake example edited into problems of every kind its model allows.
pub(crate) fn broken_brake() -> (tempfile::TempDir, std::path::PathBuf) {
    let (d, root) = crate::disk::tests::brake();
    let sys = root.join("requirements/system/brake.md");
    let t = std::fs::read_to_string(&sys).unwrap();
    // A reviewed target's text changed: the links to it are suspect.
    let t = t.replacen("apply the brakes when", "apply the brakes at once when", 1);
    std::fs::write(&sys, t).unwrap();
    let sw = root.join("requirements/software/brake-sw.md");
    let t = std::fs::read_to_string(&sw).unwrap();
    std::fs::write(
        &sw,
        t.replacen("status=\"", "latency_ms=\"-3\" status=\"", 1),
    )
    .unwrap();
    let broken = concat!(
        "# Broken\n\n",
        "<tyr-item type=\"sys_req\" asil=\"D\">\n\n### No id\n\nTODO: describe the sys_req.\n\n",
        "<tyr-field name=\"key\">SYS-BRK-1</tyr-field>\n</tyr-item>\n\n",
        "<tyr-item id=\"not-a-uuid\" type=\"sys_req\" asil=\"X\" color=\"red\">\n\n",
        "### Bad\n\nIt names <tyr-ref target=\"SYS-NOPE-9\"/> and ",
        "<tyr-ref target=\"SYS-BRK-2\">old text</tyr-ref>, and SYS-BRK-2 plainly.\n\n",
        "<tyr-link type=\"refines\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n",
        "<tyr-link type=\"bogus\" target=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\"/>\n",
        "<tyr-link type=\"satisfies\" target=\"00000000-0000-4000-8000-000000000000\"/>\n",
        "<tyr-link type=\"relates\" target=\"SYS-BRK-2\"/>\n",
        "</tyr-item>\n\n",
        "<tyr-item id=\"7712bd70-d5e9-4d9f-92a2-e1c40e5490e6\" type=\"sys_req\" asil=\"A\">\n\n",
        "### Twice\n\n<tyr-field name=\"key\">SYS-BRK-90</tyr-field>\n</tyr-item>\n\n",
        "<tyr-item id=\"37e0304a-51db-4cfa-80bf-0c1ce641942a\" type=\"ghost\">\n\n",
        "### Ghost\n\n<tyr-link type=\"relates\" target=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\"/>\n",
        "</tyr-item>\n\n",
        "<tyr-item id=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\" type=\"note\" obsolete=\"maybe\">\n\n",
        "### Loop\n\n<tyr-link type=\"relates\" target=\"de14b8ba-a924-47ee-80e1-5624fe985f2a\"/>\n",
        "</tyr-item>\n\n",
        "<tyr-list>\n<tyr-query q='type == \"sys_req\"' sort=\"key\"/>\n</tyr-list>\n\n",
        "<tyr-table columns=\"key, title\">\n<tyr-query q='type == \"sw_req\"'/>\n</tyr-table>\n\n",
        "<tyr-list>\n<tyr-query q='bogus_var == 1'/>\n</tyr-list>\n",
    );
    std::fs::write(root.join("requirements/system/broken.md"), broken).unwrap();
    (d, root)
}

/// <tyr-item id="37e0304a-51db-4cfa-80bf-0c1ce641942a" type="unittest">
/// One snapshot is checked once: a write's findings before and after, a document's
/// findings, those around an item, `check` with any options and `diagnostics` with each
/// scope and option all read the snapshot's check, a clone of the workspace too; a new
/// snapshot is checked again.
/// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
/// </tyr-item>
#[test]
fn a_snapshot_is_checked_once() {
    let (_d, root) = broken_brake();
    let mut ws = Workspace::open(&root, Access::ReadWrite).unwrap();
    let root = ws.project().model.root.clone();
    let runs = || crate::check::runs(&root);
    let before = runs();
    let id = ws.project().items[0].id.clone();
    ws.findings(&[&id], true, true).unwrap();
    ws.findings(&[&id], false, false).unwrap();
    let (ids, files) = ws.neighbours(0);
    ws.findings_around(&ids, &files).unwrap();
    crate::api::set::doc_findings(&ws, "requirements/system/brake.md").unwrap();
    for strict in [false, true] {
        for paths in [vec![], vec!["requirements/system".to_string()]] {
            let args = CheckArgs {
                strict,
                paths,
                require_externals: strict,
                ..CheckArgs::default()
            };
            run(&mut ws.clone(), &args).unwrap();
        }
    }
    for paths in [vec![], vec!["requirements".to_string()]] {
        let scope = Scope::resolve(&ws, &paths).unwrap();
        for (strict, ext) in [(false, false), (true, false), (false, true), (true, true)] {
            diagnostics(&ws.clone(), &scope, strict, ext);
        }
    }
    assert_eq!(runs() - before, 1);
    ws.refresh().unwrap();
    ws.findings(&[&id], true, true).unwrap();
    crate::api::set::doc_findings(&ws, "requirements/system/brake.md").unwrap();
    assert_eq!(runs() - before, 2);
}

/// <tyr-item id="de14b8ba-a924-47ee-80e1-5624fe985f2a" type="unittest">
/// The check a snapshot keeps gives what a check of a fresh workspace gives, field by
/// field, with and without the wording checks and required externals, over the whole
/// project, one file and one directory: for each example, the repository itself and
/// the brake example edited into problems of many kinds.
/// <tyr-link type="verifies" target="23bc0544-1b4c-4930-97d1-f3c7f1417abd"></tyr-link>
/// </tyr-item>
#[test]
fn the_kept_check_is_a_fresh_one() {
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for p in [
        "examples/brake",
        "examples/tractor",
        "examples/markdown",
        ".",
    ] {
        let ws = Workspace::open(&top.join(p), Access::ReadOnly).unwrap();
        assert_as_fresh(&ws, p);
    }
    let (_d, root) = broken_brake();
    let ws = Workspace::open(&root, Access::ReadOnly).unwrap();
    let n = assert_as_fresh(&ws, "broken brake");
    let diags = diagnostics(&ws, &Scope::resolve(&ws, &[]).unwrap(), true, true);
    let mut codes: Vec<&str> = diags.iter().map(|d| d.code.as_str()).collect();
    codes.sort();
    codes.dedup();
    assert!(n >= 30 && codes.len() >= 20, "{n} diagnostics: {codes:?}");
}

/// <tyr-item id="58a5b75d-ef21-45ce-b5a9-7c0e07e49cc2" type="unittest">
/// The same files give byte-identical `check`, `coverage` and `info` reports (timings
/// apart), with the walk on one thread and on eight, three times each: the examples
/// and three cases of `validation/cases`.
/// <tyr-link type="verifies" target="0403e48c-a1ae-4bfe-bdfe-5a4568555461"></tyr-link>
/// </tyr-item>
#[test]
fn the_same_files_give_the_same_report() {
    let top = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let cases = crate::api::cases::cases_dir();
    let projects = [
        (top.join("examples/brake"), vec![]),
        (top.join("examples/tractor"), vec![]),
        (top.join("examples/markdown"), vec![]),
        (cases.join("not-utf8"), vec![]),
        (cases.join("wording"), vec!["--strict".to_string()]),
        (cases.join("coverage-external-subject"), vec![]),
    ];
    for (dir, args) in &projects {
        let mut reports = Vec::new();
        for threads in [1, 8, 1, 8, 1, 8] {
            crate::store::WALK_THREADS.set(threads);
            let r = crate::api::cases::report(dir, args);
            reports.push((threads, serde_json::to_string(&r).unwrap()));
        }
        crate::store::WALK_THREADS.set(0);
        for (threads, r) in &reports[1..] {
            assert!(
                *r == reports[0].1,
                "{} on {threads} threads differs:\n{r}\n{}",
                dir.display(),
                reports[0].1
            );
        }
    }
}

/// <tyr-item id="7a3e5c91-4d2b-4f68-9b1e-0c6f8a2d4e57" type="unittest">
/// A link into an external project that a selection item selects from, to an item no
/// selection item selects, is a `link-outside-selection` warning naming the link type,
/// the target, the selection items and their type; a link to a selected item, into an
/// external no selection selects from, from an obsolete item, and into an unavailable
/// external is not.
/// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
/// </tyr-item>
#[test]
fn link_outside_selection() {
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let id = |n: u8| format!("{n:08x}-0000-4000-8000-0000000000d0");
    let item = |n: u8, ty: &str, attrs: &str, body: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\"{attrs}>\nX{n}\n{body}</tyr-item>\n\n",
            id(n)
        )
    };
    for (p, pid, ty) in [("ext", "demo/ext", "req"), ("lib", "demo/lib", "rule")] {
        std::fs::create_dir_all(top.join(p)).unwrap();
        std::fs::write(
            top.join(p).join("tyr-model.yaml"),
            format!("id: {pid}\nfiles:\n  - {{name: markdown, tags: hidden}}\nitems:\n  - name: {ty}\n    fields: [{{name: key, type: string, unique: true}}]\n"),
        )
        .unwrap();
    }
    let (ext, lib) = (top.join("ext"), top.join("lib"));
    std::fs::write(
        ext.join("e.md"),
        item(1, "req", " key=\"PRD-1\"", "") + &item(2, "req", " key=\"PRD-2\"", ""),
    )
    .unwrap();
    std::fs::write(lib.join("l.md"), item(3, "rule", " key=\"L-1\"", "")).unwrap();
    let dir = top.join("main");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("tyr-model.yaml"),
        concat!(
            "id: demo/main\n",
            "files:\n  - {name: markdown, tags: hidden}\n",
            "externals:\n  - {id: demo/ext, path: ../ext, readonly: true}\n",
            "  - {id: demo/lib, path: ../lib, readonly: true}\n",
            "  - {id: demo/gone, path: ../gone, readonly: true}\n",
            "items:\n  - name: need\n    fields: [{name: key, type: string, unique: true}]\n",
            "  - name: scope\n    selection: true\n    fields: [{name: key, type: string, unique: true}]\n",
            "links:\n  - {name: allocates, from: need, to: ['demo/ext:req', 'demo/lib:rule', 'demo/gone:*']}\n",
        ),
    )
    .unwrap();
    let link = |p: &str, n: u8| {
        format!(
            "<tyr-link type=\"allocates\" project=\"{p}\" target=\"{}\"/>\n",
            id(n)
        )
    };
    let text = [
        item(
            0x10,
            "scope",
            " key=\"SCOPE-1\"",
            &format!(
                "<tyr-list>\n<tyr-ref project=\"demo/ext\" target=\"{}\"/>\n</tyr-list>\n",
                id(1)
            ),
        ),
        item(0x11, "need", " key=\"N-1\"", &link("demo/ext", 1)),
        item(0x12, "need", " key=\"N-2\"", &link("demo/ext", 2)),
        item(
            0x13,
            "need",
            " key=\"N-3\" obsolete=\"true\"",
            &link("demo/ext", 2),
        ),
        item(0x14, "need", " key=\"N-4\"", &link("demo/lib", 3)),
        item(0x15, "need", " key=\"N-5\"", &link("demo/gone", 9)),
    ]
    .concat();
    std::fs::write(dir.join("m.md"), text).unwrap();
    let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
    let r = run(&mut ws, &CheckArgs::default()).unwrap();
    let found: Vec<(Option<&str>, &str)> = (r.diagnostics.iter().flatten())
        .filter(|d| d.code == crate::diagnostic::Code::LinkOutsideSelection)
        .map(|d| (d.item.as_deref(), d.message.as_str()))
        .collect();
    assert_eq!(
        found,
        [(
            Some("N-2"),
            "link 'allocates' to demo/ext:PRD-2, which no selection of this project includes (selections from demo/ext: SCOPE-1); select it in a `scope` item, or link to an item they select"
        )]
    );
    assert!(
        (r.diagnostics.iter().flatten())
            .any(|d| d.code == crate::diagnostic::Code::ExternalUnavailable),
        "demo/gone is not available"
    );
}

/// <tyr-item id="c06411f9-9c03-4606-811a-84993b4a5958" type="unittest">
/// A link of a rule with `outside_selection: true` to an item that is not selected gets no
/// warning, and one to an item that is selected gets `link-inside-selection`, naming who
/// selects it. Of a link in a selection item only its own selection counts; one in an item
/// that selects nothing of that project is compared with them all. A rule of the same name
/// for another item type, another link type and a link of an obsolete item stay as they
/// were, and nothing is said while what is selected is not known.
/// <tyr-link type="verifies" target="8af1db25-4ff9-4b65-a2f0-17c955b9b82c"></tyr-link>
/// <tyr-link type="verifies" target="3add3c17-a60a-458a-97cf-1b7c86f2fbef"></tyr-link>
/// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
/// </tyr-item>
#[test]
fn a_link_meant_to_leave_the_selection() {
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let id = |n: u8| format!("{n:08x}-0000-4000-8000-0000000000d1");
    let fields = "fields: [{name: key, type: string, unique: true}]";
    let item = |n: u8, ty: &str, key: &str, body: &str| {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\" key=\"{key}\">\nX{n}\n{body}</tyr-item>\n\n",
            id(n)
        )
    };
    let selects = |n: u8| {
        format!(
            "<tyr-list>\n<tyr-ref project=\"demo/ext\" target=\"{}\"/>\n</tyr-list>\n",
            id(n)
        )
    };
    let link = |ty: &str, n: u8| {
        format!(
            "<tyr-link type=\"{ty}\" project=\"demo/ext\" target=\"{}\"/>\n",
            id(n)
        )
    };
    let (ext, main) = (top.join("ext"), top.join("main"));
    std::fs::create_dir_all(&ext).unwrap();
    std::fs::create_dir_all(&main).unwrap();
    std::fs::write(
        ext.join("tyr-model.yaml"),
        format!("id: demo/ext\nfiles: [{{name: markdown, tags: hidden}}]\nitems:\n  - name: req\n    {fields}\n"),
    )
    .unwrap();
    let reqs: String = (1..=3)
        .map(|n| item(n, "req", &format!("R-{n}"), ""))
        .collect();
    std::fs::write(ext.join("e.md"), reqs).unwrap();
    std::fs::write(
        main.join("tyr-model.yaml"),
        format!(
            concat!(
                "id: demo/main\nfiles: [{{name: markdown, tags: hidden}}]\n",
                "externals: [{{id: demo/ext, path: ../ext, readonly: true}}]\n",
                "items:\n",
                "  - name: need\n    {f}\n",
                "  - name: change\n    {f}\n",
                "  - name: order\n    selection: true\n    {f}\n",
                "links:\n",
                "  - {{name: replaces, from: need, to: 'demo/ext:req'}}\n",
                "  - {{name: replaces, from: [order, change], to: 'demo/ext:req', outside_selection: true}}\n",
                "  - {{name: uses, to: 'demo/ext:*'}}\n",
            ),
            f = fields
        ),
    )
    .unwrap();
    let text = [
        item(0x10, "order", "O-1", &(selects(1) + &link("replaces", 2))),
        item(0x11, "order", "O-2", &(selects(2) + &link("replaces", 1))),
        item(0x12, "order", "O-3", &(selects(1) + &link("replaces", 1))),
        item(0x13, "order", "O-4", &link("replaces", 3)),
        item(0x14, "change", "C-1", &link("replaces", 1)),
        item(0x15, "change", "C-2", &link("replaces", 3)),
        item(0x16, "need", "N-1", &link("replaces", 3)),
        item(0x17, "need", "N-2", &link("replaces", 1)),
        item(0x18, "change", "C-3", &link("uses", 3)),
        item(0x19, "change", "C-4", &link("replaces", 1))
            .replace("type=\"change\"", "type=\"change\" obsolete=\"true\""),
    ]
    .concat();
    let found = |text: &str| -> Vec<(String, String)> {
        std::fs::write(main.join("m.md"), text).unwrap();
        let mut ws = Workspace::open(&main, Access::ReadOnly).unwrap();
        let r = run(&mut ws, &CheckArgs::default()).unwrap();
        (r.diagnostics.iter().flatten())
            .filter(|d| d.code.as_str().ends_with("side-selection"))
            .map(|d| (d.item.clone().unwrap_or_default(), d.message.clone()))
            .collect()
    };
    let inside = |by: &str| {
        format!(
            "link 'replaces' to demo/ext:R-1, which this project still selects ({by}): both apply; leave it out of the selection, or remove the link"
        )
    };
    let outside = |ty: &str| {
        format!(
            "link '{ty}' to demo/ext:R-3, which no selection of this project includes (selections from demo/ext: O-1, O-2, O-3); select it in a `order` item, or link to an item they select"
        )
    };
    let all = [
        ("O-3", inside("O-3")),
        ("C-1", inside("O-1, O-3")),
        ("N-1", outside("replaces")),
        ("C-3", outside("uses")),
    ]
    .map(|(k, m)| (k.to_string(), m));
    assert_eq!(found(&text), all);
    let broken = "<tyr-list>\n<tyr-query project=\"demo/ext\" q='nofield == 1'/>\n</tyr-list>\n";
    assert_eq!(found(&(text + &item(0x20, "order", "O-9", broken))), []);
}

/// <tyr-item id="5b8e1d74-a2c6-4f39-8d05-7c1f3e9b6a42" type="unittest">
/// What the selections are about is worked out once for a check: with 16 times as many links
/// into a product and as many selected items, and with 16 more listed projects that no
/// selection asks, the work grows as the links do.
/// <tyr-link type="verifies" target="9c6bc14c-508e-48d9-9840-5c5ab0839ffe"></tyr-link>
/// </tyr-item>
#[test]
fn links_into_a_selection_grow_with_the_links() {
    let d = tempfile::tempdir().unwrap();
    let top = crate::store::canonical(d.path()).unwrap();
    let id = crate::growth::id_in;
    let make = |n: usize, others: usize| {
        let model = "items:\n  - name: need\n  - {name: scope, selection: true}\nlinks:\n  - {name: allocates, from: need, to: 'demo/p0:req'}\n";
        let mut text = format!(
            "<tyr-item id=\"{}\" type=\"scope\">\nPart\n\n<tyr-list>\n<tyr-query project=\"demo/p0\" q='title != \"R0\"'/>\n</tyr-list>\n</tyr-item>\n\n",
            id(0xfffe, 0)
        );
        for i in 0..n {
            text += &format!(
                "<tyr-item id=\"{}\" type=\"need\">\nN{i}\n<tyr-link type=\"allocates\" project=\"demo/p0\" target=\"{}\"/>\n</tyr-item>\n\n",
                id(0xffff, i),
                id(0, i)
            );
        }
        crate::growth::with_projects(&top, (n, others), model, &text)
    };
    let (small, large) = (make(20, 1), make(320, 16));
    let check = |ws: &Workspace| {
        let found = crate::check::check_known(&ws.snapshot().world()).0;
        let outside = crate::diagnostic::Code::LinkOutsideSelection;
        assert_eq!(found.iter().filter(|d| d.code == outside).count(), 1);
    };
    let g = crate::growth::growth(19, || check(&small), || check(&large));
    assert!(g.ratio() < crate::growth::LIMIT, "{g}");
}
