//! Selections (ADR 0047): the items an item of a type marked `selection: true` selects,
//! which `selected("TYPE")` in a query reads.
//!
//! An item's selection is what the lists and tables written in it name: the targets of
//! their references and the items their queries find, in any loaded project, live (never
//! the rows written). Only the opened project's selection items count, whichever project
//! a query runs over, and an obsolete one selects nothing. A query in a selection item
//! may not call `selected` (`tyr check` refuses it), so a selection never depends on
//! another; computing them meets a guard, never a loop.
//!
//! A query that cannot be answered finds nothing, which is not what it asks for: what its item
//! selects of that project is then not known ([`Unknown`]), and `selected` is refused there. An
//! item that is not read, or whose type the model has not, is in no list: of every type it may be
//! of nothing is known ([`crate::scan::Unread`]).

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::sync::Arc;

use cel::common::ast::{Expr, LiteralValue};

use crate::graph::{ItemRef, World};
use crate::refs::{Child, QueryError, Target};

mod changes;
pub(crate) use changes::words;
pub use changes::{Changes, Waits};

/// The selections of the opened project of one state.
#[derive(Debug, Default)]
pub struct Selections {
    /// The opened project's id, else "this project", for messages.
    project: String,
    /// Its selection types, in the model's order.
    types: Vec<String>,
    /// Each selection item, in project order.
    pub items: Vec<Selecting>,
    /// By selection type: the items its items select.
    sets: HashMap<String, HashSet<ItemRef>>,
    /// What of them is not known, in the order it is written.
    pub unknown: Vec<Unknown>,
}

/// A query or reference of a selection item that cannot be answered, a tag in it that is not
/// read, or an item not read that may be a selection. One into a project that
/// is listed but not available is none: no item of that project is loaded, so no answer about
/// a loaded one depends on it.
#[derive(Debug)]
pub struct Unknown {
    /// The selection item, its index in the opened project; `None` where it is not read.
    pub item: Option<usize>,
    /// Its type, or one it may be of.
    pub ty: String,
    /// The project whose items it may select; `None` where that cannot be told: any.
    pub project: Option<usize>,
    pub file: String,
    pub line: usize,
    pub col: usize,
    /// Its tag, and why it has no answer.
    pub why: String,
}

impl Unknown {
    /// Whether what is selected of project `k` depends on it.
    pub fn concerns(&self, k: usize) -> bool {
        self.project.is_none_or(|p| p == k)
    }
}

/// How the refusal of `selected` starts where the selection is not known, by which
/// [`refused_unknown`] knows it.
const NOT_KNOWN: &str = "the selection is not known";

/// Whether `e` refuses a query since it asks a selection that is not known.
pub(crate) fn refused_unknown(e: &crate::Error) -> bool {
    e.message.starts_with(NOT_KNOWN)
}

/// A selection item of the opened project and what it selects.
#[derive(Debug)]
pub struct Selecting {
    /// Its index in the opened project.
    pub item: usize,
    pub selected: HashSet<ItemRef>,
    /// The projects its queries and references look in, whatever they find.
    pub looks_in: BTreeSet<usize>,
    /// The item types its queries ask for, by the project they ask.
    pub asks_for: BTreeSet<(usize, String)>,
}

thread_local! {
    /// Set while this thread computes selections: a `selected` met then is refused.
    static COMPUTING: Cell<bool> = const { Cell::new(false) };
    /// How often this thread computed selections, for the tests.
    #[cfg(test)]
    static COMPUTED: Cell<usize> = const { Cell::new(0) };
}

impl Selections {
    /// The selections of `world`'s opened project, computed once per state when the world
    /// keeps its queries' answers. Refused while they are being computed.
    pub fn of(world: &World) -> Result<Arc<Selections>, String> {
        if COMPUTING.with(Cell::get) {
            return Err("a selection cannot depend on selected(): the queries of a selection item may not call it".into());
        }
        let Some(memo) = world.queries else {
            return Ok(Arc::new(compute(world)));
        };
        let mut kept = memo.selections.lock().unwrap_or_else(|e| e.into_inner());
        Ok(kept.get_or_insert_with(|| Arc::new(compute(world))).clone())
    }

    /// Whether `r` is in the selection of some item of type `ty`; an error naming the
    /// selection types when `ty` is none of them.
    pub fn contains(&self, ty: &str, r: ItemRef) -> Result<bool, String> {
        match self.sets.get(ty) {
            Some(set) => Ok(set.contains(&r)),
            None => Err(self.unknown(ty)),
        }
    }

    /// Why `selected(ty)` has no answer for any item of project `k`: a query of the selection
    /// has none. `None` as `ty`: a type not named as such, which may be any.
    pub(super) fn refused(&self, world: &World, ty: Option<&str>, k: usize) -> Option<String> {
        let u = (self.unknown.iter()).find(|u| ty.is_none_or(|ty| u.ty == ty) && u.concerns(k))?;
        let own = world.own().project;
        let item = match u.item {
            Some(i) => crate::graph::key_or_short(own, &own.items[i]),
            None => format!("{}:{}", u.file, u.line),
        };
        Some(format!("{NOT_KNOWN} (type '{}'): {item}: {}", u.ty, u.why))
    }

    /// Whether all that is selected of project `k` is known.
    pub fn known(&self, k: usize) -> bool {
        !self.unknown.iter().any(|u| u.concerns(k))
    }

    /// Whether an item of type `ty` may be there that is not read as one.
    pub fn unread(&self, ty: &str) -> bool {
        self.unknown.iter().any(|u| u.ty == ty)
    }

    /// Why `ty` cannot be named in `selected`.
    pub fn unknown(&self, ty: &str) -> String {
        unknown_type(ty, &self.project, &self.types)
    }

    /// Whether any selection item selects `r`.
    pub fn any(&self, r: ItemRef) -> bool {
        self.sets.values().any(|s| s.contains(&r))
    }
}

/// The refusal of `selected("TYPE")` for a `ty` that is no selection type of `project`.
pub fn unknown_type(ty: &str, project: &str, types: &[impl AsRef<str>]) -> String {
    let names: Vec<&str> = types.iter().map(AsRef::as_ref).collect();
    format!(
        "'{ty}' is no selection type of {project}; {}{}",
        match names.is_empty() {
            true => "the model marks no item type `selection: true`".to_string(),
            false => format!("selection types: {}", names.join(", ")),
        },
        crate::diagnostic::suggestion(ty, &names)
    )
}

/// Marks this thread as computing selections while it lives.
struct Computing;

impl Computing {
    fn start() -> Computing {
        COMPUTING.with(|c| c.set(true));
        Computing
    }
}

impl Drop for Computing {
    fn drop(&mut self) {
        COMPUTING.with(|c| c.set(false));
    }
}

fn compute(world: &World) -> Selections {
    let computing = Computing::start();
    #[cfg(test)]
    COMPUTED.with(|c| c.set(c.get() + 1));
    let own = world.own();
    let p = own.project;
    let model = &p.model;
    let types: Vec<String> = model
        .selection_types()
        .iter()
        .map(|t| t.to_string())
        .collect();
    let mut sets: HashMap<String, HashSet<ItemRef>> =
        types.iter().map(|t| (t.clone(), HashSet::new())).collect();
    let mut items: Vec<Selecting> = Vec::new();
    let mut unknown = Vec::new();
    if !types.is_empty() {
        for u in &p.unread {
            unknown.extend(u.types.iter().map(|ty| Unknown {
                item: None,
                ty: ty.clone(),
                project: None,
                file: u.file.clone(),
                line: u.line,
                col: u.col,
                why: u.why.clone(),
            }));
        }
        // A tag that is not read is in no list, nor is a list that is not closed.
        for (i, it) in p.items.iter().enumerate() {
            if !it.obsolete && model.item_type(&it.item_type).is_none() {
                for ty in crate::scan::may_be_selection(model, &it.file, Some(&it.item_type)) {
                    unknown.push(Unknown {
                        item: Some(i),
                        ty,
                        project: None,
                        file: it.file.clone(),
                        line: it.line,
                        col: it.col,
                        why: match it.item_type.trim() {
                            "" => "the item has no type".to_string(),
                            t => format!("'{t}' is no item type of the model"),
                        },
                    });
                }
            }
            if !it.obsolete
                && types.contains(&it.item_type)
                && let Some(d) = crate::refs::unread_tag(p, &it.file, it.line..=it.end_line)
            {
                unknown.push(Unknown {
                    item: Some(i),
                    ty: it.item_type.clone(),
                    project: None,
                    file: it.file.clone(),
                    line: d.line,
                    col: d.col,
                    why: d.message.clone(),
                });
            }
        }
        for (li, l) in p.lists.iter().enumerate() {
            let Some(i) = l.item else { continue };
            let it = &p.items[i];
            if it.obsolete || !types.contains(&it.item_type) {
                continue;
            }
            let mut selected = HashSet::new();
            let (mut looks_in, mut asks_for) = (BTreeSet::new(), BTreeSet::new());
            let mut cannot = |project, line, col, why| {
                let ty = it.item_type.clone();
                unknown.push(Unknown {
                    item: Some(i),
                    ty,
                    project,
                    file: it.file.clone(),
                    line,
                    col,
                    why,
                });
            };
            // With a wrong column its rows wait, so a change of what it selects would pass unseen.
            if let Some(why) = crate::refs::column_problem(world, li) {
                cannot(None, l.line, l.col, why);
            }
            for c in crate::refs::children(p, li) {
                match c {
                    Child::Ref(r) => {
                        let x = &p.refs[r];
                        match crate::refs::target_in(world, 0, &x.target, x.project.as_deref()) {
                            Target::Found { item, .. } => {
                                looks_in.insert(item.project);
                                selected.insert(item);
                            }
                            // Which item was meant cannot be told.
                            Target::UnknownProject(p) => {
                                let e = QueryError::UnknownProject(p.to_string());
                                let why =
                                    format!("<tyr-ref target=\"{}\">: {}", x.target, e.message());
                                cannot(None, x.line, x.col, why);
                            }
                            Target::Missing => {
                                let of = x.project.as_deref().and_then(|p| world.index_of(p));
                                cannot(of, x.line, x.col, "<tyr-ref> without a target".into());
                            }
                            // One that names no item selects none, and is reported.
                            Target::Dangling | Target::Unavailable(_) => {
                                looks_in.extend(match x.project.as_deref() {
                                    None => Some(0),
                                    Some(p) => world.index_of(p),
                                });
                            }
                        }
                    }
                    Child::Query(q) => {
                        let x = &p.queries[q];
                        let project = match x.spec.project.as_deref() {
                            Some(id) if model.id.as_deref() != Some(id) => world.index_of(id),
                            _ => Some(0),
                        };
                        if let Some(k) = project {
                            looks_in.insert(k);
                            if let Ok(q) = crate::query::Query::compile(&x.spec.q) {
                                let types = q.types_named().into_iter();
                                asks_for.extend(types.map(|t| (k, t.to_string())));
                            }
                        }
                        match crate::refs::unanswered(world, x) {
                            None => selected
                                .extend(crate::refs::rows_of(world, 0, x).unwrap_or_default()),
                            Some(QueryError::Unavailable(_)) => {}
                            Some(e) => {
                                let why = format!("<tyr-query q='{}'>: {}", x.spec.q, e.message());
                                cannot(crate::refs::asked(world, x), x.line, x.col, why);
                            }
                        }
                    }
                }
            }
            if let Some(set) = sets.get_mut(&it.item_type) {
                set.extend(selected.iter().copied());
            }
            match items.iter_mut().find(|s| s.item == i) {
                Some(s) => {
                    s.selected.extend(selected);
                    s.looks_in.extend(looks_in);
                    s.asks_for.extend(asks_for);
                }
                None => items.push(Selecting {
                    item: i,
                    selected,
                    looks_in,
                    asks_for,
                }),
            }
        }
    }
    drop(computing);
    items.sort_by_key(|s| s.item);
    Selections {
        project: model.id.clone().unwrap_or_else(|| "this project".into()),
        types,
        items,
        sets,
        unknown,
    }
}

/// Whether the query `source` calls `selected`: compiled only when the word is in it.
pub fn calls_selected(source: &str) -> bool {
    source.contains("selected")
        && crate::query::Query::compile(source).is_ok_and(|q| q.calls("selected"))
}

/// The type names `selected` is called with in `e`: `Some` for a string literal, `None`
/// for any other argument.
pub(super) fn selected_names(e: &cel::IdedExpr, out: &mut Vec<Option<String>>) {
    match &e.expr {
        Expr::Call(c) => {
            if c.func_name == "selected" && c.target.is_some() {
                out.push(None);
            } else if c.func_name == "selected" {
                out.push(match c.args.first().map(|a| &a.expr) {
                    Some(Expr::Literal(LiteralValue::String(s))) => Some(s.inner().to_string()),
                    _ => None,
                });
            }
            if let Some(t) = &c.target {
                selected_names(t, out);
            }
            for a in &c.args {
                selected_names(a, out);
            }
        }
        Expr::Comprehension(c) => {
            for x in [
                &c.iter_range,
                &c.accu_init,
                &c.loop_cond,
                &c.loop_step,
                &c.result,
            ] {
                selected_names(x, out);
            }
        }
        Expr::List(l) => l.elements.iter().for_each(|x| selected_names(x, out)),
        Expr::Map(m) => {
            for en in &m.entries {
                if let cel::common::ast::EntryExpr::MapEntry(me) = &en.expr {
                    selected_names(&me.key, out);
                    selected_names(&me.value, out);
                }
            }
        }
        Expr::Select(s) => selected_names(&s.operand, out),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use crate::api::{Access, Workspace};
    use crate::diagnostic::Code;
    use crate::graph::World;

    const MAIN: &str = concat!(
        "id: demo/main\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "externals:\n  - {id: demo/ext, path: ../ext, readonly: true}\n",
        "items:\n  - name: need\n",
        "  - {name: a_scope, selection: true}\n",
        "  - {name: b_scope, selection: true}\n",
    );

    const EXT: &str = concat!(
        "id: demo/ext\n",
        "files:\n  - {name: markdown, tags: hidden}\n",
        "items:\n  - name: req\n    fields: [{name: part, type: string}]\n",
    );

    fn id(n: u8) -> String {
        format!("{n:08x}-0000-4000-8000-0000000000c0")
    }

    fn item(n: u8, ty: &str, attrs: &str, body: &str) -> String {
        format!(
            "<tyr-item id=\"{}\" type=\"{ty}\"{attrs}>\nX{n}\n{body}</tyr-item>\n\n",
            id(n)
        )
    }

    /// The titles of the items of project `k` the query finds, or why it fails.
    fn found(w: &World, k: usize, q: &str) -> Result<Vec<String>, String> {
        let m = w.member(k).unwrap();
        let all: Vec<usize> = (0..m.project.items.len()).collect();
        let q = crate::query::Query::compile(q).map_err(|e| e.message)?;
        let hits = q.filter(w, k, m.graph, &all).map_err(|e| e.message)?;
        Ok(hits
            .iter()
            .map(|&i| m.project.items[i].title.clone())
            .collect())
    }

    /// <tyr-item id="8d2f4a6c-3b1e-4f79-a5c0-9e7d1b3f6a28" type="unittest">
    /// `selected("TYPE")` is true for the items the lists and tables of the opened
    /// project's items of a selection type name, by reference or query, over the external
    /// project and over the opened one, and false for another type's selection; an
    /// obsolete selection item selects nothing; a type that is no selection type, or no
    /// type, is refused naming the selection types; a query in a selection item that calls
    /// `selected` makes what is selected of the project it asks unknown, and of no other,
    /// `check` reports it, a table gets no rows from it,
    /// `--fix` leaves its list's and its table's text, no item is listed by it, and in the item's text
    /// as a reader sees it the list shows it refused; the selections are computed once per
    /// state; `tyr model` says which types select.
    /// <tyr-link type="verifies" target="a1b83ea4-db0f-47f9-afb2-e1032b3038c9"></tyr-link>
    /// <tyr-link type="verifies" target="eeff6881-84dc-40f4-99e1-336ee13d4cc5"></tyr-link>
    /// </tyr-item>
    #[test]
    fn selected_names_the_selection() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let (dir, ext) = (top.join("main"), top.join("ext"));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::create_dir_all(&ext).unwrap();
        std::fs::write(dir.join("tyr-model.yaml"), MAIN).unwrap();
        std::fs::write(ext.join("tyr-model.yaml"), EXT).unwrap();
        let mut e = String::new();
        for (n, part) in [
            (1u8, "wipe"),
            (2, "wipe"),
            (3, "wash"),
            (4, "rain"),
            (5, "rain"),
        ] {
            e += &item(n, "req", &format!(" part=\"{part}\""), "");
        }
        std::fs::write(ext.join("e.md"), e).unwrap();
        let table =
            |body: &str| format!("<tyr-table columns=\"key, title\">\n{body}\n</tyr-table>\n");
        let mut m = String::new();
        m += &item(0x10, "need", "", "");
        m += &item(
            0x11,
            "a_scope",
            "",
            &table(&format!(
                "<tyr-query project=\"demo/ext\" q='part == \"wipe\"'/>\n<tyr-query project=\"demo/ext\" q='part == \"wash\"'/>\n<tyr-ref target=\"{}\"/>",
                id(0x10)
            )),
        );
        m += &item(
            0x12,
            "b_scope",
            "",
            &format!(
                "<tyr-list>\n<tyr-ref project=\"demo/ext\" target=\"{}\"/>\n</tyr-list>\n",
                id(4)
            ),
        );
        m += &item(
            0x13,
            "a_scope",
            " obsolete=\"true\"",
            &format!(
                "<tyr-list>\n<tyr-ref project=\"demo/ext\" target=\"{}\"/>\n</tyr-list>\n",
                id(5)
            ),
        );
        m += &item(
            0x14,
            "b_scope",
            "",
            &format!(
                "{}<tyr-list>\n<tyr-query project=\"demo/main\" q='!selected(\"a_scope\")'>\n\n- written once\n\n</tyr-query>\n</tyr-list>\n",
                table("<tyr-query project=\"demo/main\" q='selected(\"a_scope\")'/>")
            ),
        );
        std::fs::write(dir.join("m.md"), m).unwrap();
        let mut ws = Workspace::open(&dir, Access::ReadOnly).unwrap();
        let snap = ws.snapshot();
        let w = snap.world();
        let ext_k = w.index_of("demo/ext").unwrap();
        let before = super::COMPUTED.with(std::cell::Cell::get);
        let s = |v: &[&str]| Ok(v.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(
            found(&w, ext_k, "selected(\"a_scope\")"),
            s(&["X1", "X2", "X3"])
        );
        assert_eq!(found(&w, ext_k, "!selected(\"a_scope\")"), s(&["X4", "X5"]));
        assert_eq!(found(&w, ext_k, "selected(\"b_scope\")"), s(&["X4"]));
        assert_eq!(found(&w, 0, "selected(\"a_scope\")"), s(&["X16"]));
        // The queries over this project in B's second item call `selected`: what B selects of
        // it is not known.
        let e = found(&w, 0, "!selected(\"b_scope\")").unwrap_err();
        let why = "the selection is not known (type 'b_scope'): 00000014: <tyr-query q='selected(\"a_scope\")'>: a query in a selection item (b_scope) cannot call selected()";
        assert!(e.starts_with(why), "{e}");
        assert_eq!(
            super::COMPUTED.with(std::cell::Cell::get) - before,
            1,
            "computed once per state"
        );
        for (q, want) in [
            (
                "selected(\"need\")",
                "'need' is no selection type of demo/main; selection types: a_scope, b_scope",
            ),
            (
                "type == \"x\" && !selected(\"a_scop\")",
                "did you mean 'a_scope'?",
            ),
            ("selected(part)", "is no selection type"),
            ("selected()", "takes 1 argument"),
        ] {
            let e = found(&w, ext_k, q).unwrap_err();
            assert!(e.contains(want), "{q}: {e}");
        }
        // Nor does it list any rows: a table gets none from it, `--fix` leaves the text of
        // its list and table, and a reader sees it refused.
        let own = w.own().project;
        let host = (own.items.iter()).position(|it| it.id == id(0x14)).unwrap();
        let li = (own.lists.iter())
            .position(|l| l.item == Some(host))
            .unwrap();
        assert_eq!(crate::refs::table_rows(&w, 0, li), vec![]);
        assert_eq!(crate::refs::query_fixes(&w).get("m.md"), None);
        let fixes = crate::refs::table_fixes(&w);
        assert!(!fixes["m.md"].iter().any(|f| f.nth == li), "{fixes:?}");
        for t in 0..own.items.len() {
            let r = crate::graph::ItemRef {
                project: 0,
                item: t,
            };
            let by = crate::refs::listing_queries(&w, r);
            assert!(by.iter().all(|q| q.item != Some(host)), "{t}");
        }
        let shown = crate::refs::display_item(
            &w,
            crate::graph::ItemRef {
                project: 0,
                item: host,
            },
        );
        assert!(!shown.contains("No item matches"), "{shown}");
        let refused = "(query: a query in a selection item (b_scope) cannot call selected(): no selection depends on another)";
        assert_eq!(shown.matches(refused).count(), 2, "{shown}");
        drop(w);
        let r = crate::api::check::run(&mut ws, &Default::default()).unwrap();
        let codes: Vec<(Code, &str)> = (r.diagnostics.iter().flatten())
            .filter(|d| d.code == Code::InvalidQuery)
            .map(|d| (d.code, d.message.as_str()))
            .collect();
        assert_eq!(codes.len(), 2, "{codes:?}");
        for (_, m) in &codes {
            assert!(
                m.contains("a query in a selection item (b_scope) cannot call selected(): no selection depends on another"),
                "{m}"
            );
        }
        let model = ws.project().model.describe();
        assert!(
            model.contains("  a_scope  selection (the items its lists and tables name)\n"),
            "{model}"
        );
        assert_eq!(ws.project().model.to_json()["items"][1]["selection"], true);
    }
}
