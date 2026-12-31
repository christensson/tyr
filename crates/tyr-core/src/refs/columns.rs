//! The columns of a table: which are right, and what stands above them (ADR 0071). A table asks
//! the projects of its references and queries, so its columns are fields of those projects,
//! whatever the project it is written in has. The only place that decides it, for `check`, for
//! what is written and for every front end.

use super::{Child, QueryError, children, heading, heading_in, query_project, unread_tag};
use crate::api::list::TABLE_COLUMNS;
use crate::graph::World;
use crate::model::Model;
use crate::scan::Project;

/// The columns a table names, as written; none where they cannot be read. Whether they are right
/// takes the projects asked, so they are read by [`columns`] alone.
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnNames(pub(super) Vec<String>);

impl ColumnNames {
    /// Of a table that is not to be written, whose tag is reported when its file is read.
    pub(crate) fn none() -> ColumnNames {
        ColumnNames(Vec::new())
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

/// The projects a table asks.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asks {
    /// Those that can be read, in the order of its children, each once.
    pub projects: Vec<usize>,
    /// Those listed that are not available, by their ids.
    pub away: Vec<String>,
    /// It asks something that has a finding of its own: a project the model does not list, a
    /// query or reference that is not well formed.
    pub unclear: bool,
}

impl Asks {
    /// What a table in project `k` with a child into each of `named` asks (`None`: a child that
    /// names no project). One without a child asks its own project.
    pub fn of<'a>(w: &World, k: usize, named: impl IntoIterator<Item = Option<&'a str>>) -> Asks {
        let mut asks = Asks::default();
        for p in named {
            asks.add(w, k, p);
        }
        asks.or_own(k)
    }

    /// What the table in project `k` with the children `of` asks.
    fn of_children(w: &World, k: usize, of: &[Child]) -> Asks {
        let Some(m) = w.member(k) else {
            return Asks::default();
        };
        let mut asks = Asks::default();
        for c in of {
            #[cfg(test)]
            crate::growth::step();
            match *c {
                Child::Ref(r) => {
                    let x = &m.project.refs[r];
                    match x.target.is_empty() {
                        true => asks.unclear = true,
                        false => asks.add(w, k, x.project.as_deref()),
                    }
                }
                Child::Query(q) => {
                    let x = &m.project.queries[q];
                    match x.valid {
                        true => asks.add(w, k, x.spec.project.as_deref()),
                        false => asks.unclear = true,
                    }
                }
            }
        }
        asks.or_own(k)
    }

    fn add(&mut self, w: &World, k: usize, project: Option<&str>) {
        match query_project(w, k, project) {
            Ok(j) if !self.projects.contains(&j) => self.projects.push(j),
            Ok(_) => {}
            Err(QueryError::Unavailable(p)) if !self.away.contains(&p) => self.away.push(p),
            Err(QueryError::Unavailable(_)) => {}
            Err(_) => self.unclear = true,
        }
    }

    fn or_own(mut self, k: usize) -> Asks {
        if self.projects.is_empty() && self.away.is_empty() && !self.unclear {
            self.projects.push(k);
        }
        self
    }

    fn models<'w>(&self, w: &World<'w>) -> impl Iterator<Item = &'w Model> {
        (self.projects.iter()).filter_map(|&p| Some(&w.member(p)?.project.model))
    }
}

/// Whether `model` has a field `name` in any item type.
fn has(model: &Model, name: &str) -> bool {
    model.items.iter().any(|t| t.field(name).is_some())
}

fn built_in(name: &str) -> bool {
    TABLE_COLUMNS.contains(&name)
}

/// What is known of a table's columns.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Judged {
    /// What is wrong with the first that is wrong.
    pub wrong: Option<String>,
    /// How many nobody can judge: no project asked that can be read has them, and one cannot be
    /// asked.
    pub open: usize,
}

/// Judge the columns `names` of a table in project `k` that asks `asks`.
pub fn judge(w: &World, k: usize, asks: &Asks, names: &[String]) -> Judged {
    let mut judged = Judged::default();
    for c in names {
        #[cfg(test)]
        crate::growth::step();
        if built_in(c) || asks.models(w).any(|m| has(m, c)) {
            continue;
        }
        if asks.unclear || !asks.away.is_empty() {
            judged.open += 1;
        } else if judged.wrong.is_none() {
            judged.wrong = Some(wrong(w, k, asks, c));
        }
    }
    judged
}

/// What `check` says of column `c`, which no project asked has: whom the table asks, a linked
/// project that has it, and the nearest name.
fn wrong(w: &World, k: usize, asks: &Asks, c: &str) -> String {
    let id = |p: usize| match p == k {
        true => "this project",
        false => w.ids[p].unwrap_or("another project"),
    };
    let asked: Vec<&str> = asks.projects.iter().map(|&p| id(p)).collect();
    let mut m = format!(
        "<tyr-table> has column '{c}', which is no field of {}",
        asked.join(" or ")
    );
    // What the version the model names has is not known.
    if asks.projects.iter().any(|&p| w.other_version(p)) {
        return crate::check::first_get_it(&m);
    }
    let said = m.len();
    let own = w.member(k).map(|m| &m.project.model);
    if !asks.projects.contains(&k) && own.is_some_and(|m| has(m, c)) {
        m.push_str(", whose items it lists; this project has it");
    }
    let elsewhere: Vec<&str> = (own.iter().flat_map(|m| &m.externals))
        .filter(|x| {
            w.index_of(&x.id).is_some_and(|p| {
                p != k
                    && !asks.projects.contains(&p)
                    && w.member(p).is_some_and(|m| has(&m.project.model, c))
            })
        })
        .map(|x| x.id.as_str())
        .collect();
    if let Some(first) = elsewhere.first() {
        m.push_str(&format!(
            "; another project has it: {} (project=\"{first}\" on the query or reference)",
            elsewhere.join(", ")
        ));
    }
    let known: Vec<&str> = (asks.models(w))
        .flat_map(|m| m.items.iter().flat_map(|t| &t.fields))
        .map(|f| f.name.as_str())
        .chain(TABLE_COLUMNS)
        .collect();
    m.push_str(&crate::diagnostic::suggestion(c, &known));
    if m.len() == said {
        m.push_str(&format!(" nor one of {}", TABLE_COLUMNS.join(", ")));
    }
    m
}

/// A table's columns: their names and what stands above each. Both are empty for a table with a
/// wrong column, which has no text to write.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Columns {
    pub names: Vec<String>,
    pub headings: Vec<String>,
    /// It asks its own project alone.
    pub(super) own: bool,
}

/// The columns of table `li` of project `k`.
pub fn columns(w: &World, k: usize, li: usize) -> Columns {
    match w.member(k) {
        Some(m) => columns_of(w, k, li, &children(m.project, li)).0,
        None => Columns::default(),
    }
}

/// [`columns`] of a table whose children are `of`, with the judgement and what it asks.
pub(super) fn columns_of(w: &World, k: usize, li: usize, of: &[Child]) -> (Columns, Judged, Asks) {
    let none = |judged, asks| (Columns::default(), judged, asks);
    let table = (w.member(k)).map(|m| (m.project, &m.project.lists[li]));
    let Some((project, l, names)) =
        table.and_then(|(p, l)| Some((p, l, l.columns.as_ref().filter(|c| !c.is_empty())?)))
    else {
        return none(Judged::default(), Asks::default());
    };
    let names = &names.0;
    let mut asks = Asks::of_children(w, k, of);
    let mut judged = judge(w, k, &asks, names);
    // A tag in it that is not read may ask the project that has the column.
    if judged.wrong.is_some() && unread_tag(project, &l.file, l.line..=l.end_line).is_some() {
        asks.unclear = true;
        judged = judge(w, k, &asks, names);
    }
    if judged.wrong.is_some() {
        return none(judged, asks);
    }
    let columns = Columns {
        names: names.clone(),
        headings: headings(w, &asks, names),
        own: asks.projects == [k],
    };
    (columns, judged, asks)
}

/// What is wrong with the columns of table `li` of the opened project, if anything.
pub(crate) fn problem(w: &World, li: usize) -> Option<String> {
    let of = children(w.own().project, li);
    columns_of(w, 0, li, &of).1.wrong
}

/// Why the columns `names` are refused for a new table of the opened project with a child into
/// each of `projects` (`None`: this one), before anything is written.
pub fn refused(w: &World, projects: &[Option<&str>], names: &[String]) -> Option<String> {
    match names.is_empty() {
        true => Some(super::NO_COLUMNS.to_string()),
        false => judge(w, 0, &Asks::of(w, 0, projects.iter().copied()), names).wrong,
    }
}

/// What stands above each of the columns `names` of a table that asks `asks`: the name the
/// projects asked that have it give it (ADR 0037), each different one once, in the order they
/// are asked.
pub(super) fn headings(w: &World, asks: &Asks, names: &[String]) -> Vec<String> {
    (names.iter())
        .map(|c| {
            let mut said: Vec<String> = Vec::new();
            for m in asks.models(w).filter(|m| built_in(c) || has(m, c)) {
                let h = heading_in(m, c);
                if !said.iter().any(|s| same(s, &h)) {
                    said.push(h);
                }
            }
            match said.is_empty() {
                true => heading(c),
                false => said.join(" / "),
            }
        })
        .collect()
}

/// Whether two names differ only as `display.names` writes them: in case, blanks, `_` or `-`.
fn same(a: &str, b: &str) -> bool {
    let plain = |s: &str| -> String {
        (s.chars()
            .filter(|c| !c.is_whitespace() && !matches!(c, '_' | '-')))
        .flat_map(char::to_lowercase)
        .collect()
    };
    a == b || plain(a) == plain(b)
}

/// Every table's children at once, by its place in [`Project::lists`]: one pass over the
/// references and queries, for what looks at all tables.
pub(super) fn all_children(project: &Project) -> Vec<Vec<Child>> {
    let mut all: Vec<Vec<((usize, usize), Child)>> = vec![Vec::new(); project.lists.len()];
    for (r, x) in project.refs.iter().enumerate() {
        if let Some(of) = x.list.and_then(|li| all.get_mut(li)) {
            of.push(((x.line, x.col), Child::Ref(r)));
        }
    }
    for (q, x) in project.queries.iter().enumerate() {
        if let Some(of) = all.get_mut(x.list) {
            of.push(((x.line, x.col), Child::Query(q)));
        }
    }
    (all.into_iter())
        .map(|mut of| {
            of.sort_by_key(|(at, _)| *at);
            of.into_iter().map(|(_, c)| c).collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::document::contradicting::contradicting;
    use crate::api::{Access, Workspace};
    use std::path::Path;

    fn open(dir: &Path) -> Workspace {
        Workspace::open(dir, Access::ReadOnly).unwrap()
    }

    fn table(columns: &str, children: &[&str]) -> String {
        let children = children.join("\n");
        format!("<tyr-table columns=\"{columns}\">\n{children}\n</tyr-table>\n\n")
    }

    const THEIRS: &str = "<tyr-query project=\"t/platform\" q='type == \"prd_req\"'/>";
    const OURS: &str = "<tyr-query q='type == \"prd_req\"'/>";

    /// The vehicle with a field `owner` that only it has, `t.md` holding `text`, and a third
    /// project, listed and asked by nothing, whose type has `neds` and `extra`.
    fn vehicle(top: &Path, text: &str) -> std::path::PathBuf {
        contradicting(top);
        let dir = top.join("vehicle");
        let model = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
        let model = model
            .replacen(
                "externals:\n",
                "externals:\n  - {id: t/third, path: ../third}\n",
                1,
            )
            .replacen(
                "  - name: van_note\n    fields:\n",
                "  - name: van_note\n    fields:\n      - {name: owner, type: string}\n",
                1,
            );
        assert!(model.contains("t/third") && model.contains("owner"));
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        std::fs::write(dir.join("t.md"), text).unwrap();
        std::fs::create_dir_all(top.join("third")).unwrap();
        std::fs::write(
            top.join("third/tyr-model.yaml"),
            "id: t/third\nitems:\n  - name: x\n    fields:\n      - {name: extra, type: string}\n      - {name: sits, type: string}\n",
        )
        .unwrap();
        dir
    }

    /// What is known of the columns of each table of `t.md`, and its headings.
    fn known(ws: &Workspace) -> Vec<(Judged, Vec<String>)> {
        let snap = ws.snapshot();
        let w = snap.world();
        let p = w.own().project;
        (0..p.lists.len())
            .filter(|&li| p.lists[li].file == "t.md" && p.lists[li].columns.is_some())
            .map(|li| {
                let of = children(p, li);
                let (columns, judged, _) = columns_of(&w, 0, li, &of);
                assert_eq!(columns.names.len(), columns.headings.len());
                (judged, columns.headings)
            })
            .collect()
    }

    /// <tyr-item id="479ab89e-09ef-448d-96a5-2c0e03b71f00" type="unittest">
    /// A column is right when a project the table asks has it, in any type: of the other project
    /// alone, of this one, of one of both. A misspelt one is an error that names the nearest,
    /// also where a linked project that the table does not ask has that very name; so is one
    /// that only this project has over the other's items alone, and one of the other project
    /// where no child names it. A table without a child asks its own project.
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_column_is_judged_by_the_projects_asked() {
        let d = tempfile::tempdir().unwrap();
        let by_ref =
            "<tyr-ref target=\"aaaaaaaa-0000-4000-8000-000000000002\" project=\"t/platform\"/>";
        let right = [
            table("key, code", &[THEIRS]),
            table("key, code", &[by_ref]),
            table("owner, code", &[THEIRS, OURS]),
            table("key, owner", &[OURS]),
            table("key, owner", &[]),
        ];
        let not = "<tyr-table> has column";
        let wrong = [
            (
                table("key, cod", &[THEIRS]),
                format!("{not} 'cod', which is no field of t/platform; did you mean 'code'?"),
            ),
            (
                table("key, sits", &[THEIRS]),
                format!(
                    "{not} 'sits', which is no field of t/platform; another project has it: t/third (project=\"t/third\" on the query or reference); did you mean 'site'?"
                ),
            ),
            (
                table("key, owner", &[THEIRS]),
                format!(
                    "{not} 'owner', which is no field of t/platform, whose items it lists; this project has it"
                ),
            ),
            (
                table("key, code", &[OURS]),
                format!(
                    "{not} 'code', which is no field of this project; another project has it: t/platform (project=\"t/platform\" on the query or reference)"
                ),
            ),
            (
                table("key, hash", &[THEIRS, OURS]),
                format!(
                    "{not} 'hash', which is no field of t/platform or this project nor one of {}",
                    TABLE_COLUMNS.join(", ")
                ),
            ),
            (
                table("key, code", &[]),
                format!(
                    "{not} 'code', which is no field of this project; another project has it: t/platform (project=\"t/platform\" on the query or reference)"
                ),
            ),
        ];
        let text = right.concat() + &wrong.iter().map(|(t, _)| t.as_str()).collect::<String>();
        let ws = open(&vehicle(d.path(), &text));
        let known = known(&ws);
        for (t, (judged, headings)) in right.iter().zip(&known) {
            assert_eq!(*judged, Judged::default(), "{t}");
            assert_eq!(headings.len(), 2, "{t}");
        }
        assert_eq!(known.len(), right.len() + wrong.len());
        for ((t, says), (judged, headings)) in wrong.iter().zip(&known[right.len()..]) {
            assert_eq!(judged.wrong.as_ref(), Some(says), "{t}");
            assert_eq!(judged.open, 0, "{t}");
            assert!(headings.is_empty(), "{t}");
        }
        // Each is an error at its table, and no place where items may be missing.
        let r = crate::api::check::run(&mut ws.clone(), &Default::default()).unwrap();
        let said: Vec<&str> = (r.diagnostics.iter().flatten())
            .filter(|d| d.code == crate::diagnostic::Code::MalformedTag)
            .map(|d| d.message.as_str())
            .collect();
        assert_eq!(
            said,
            wrong.iter().map(|(_, m)| m.as_str()).collect::<Vec<_>>()
        );
        assert!(crate::not_read::of(&ws.snapshot().world()).is_empty());
    }

    /// <tyr-item id="e74ed006-e36b-4b94-af32-130644fba27a" type="unittest">
    /// A column that no project asked has is not judged while one cannot be asked: not on this
    /// machine, not listed, its query or reference not well formed, a tag of the table not read;
    /// one that a project at hand has is right then. A table that asks only what is there is
    /// judged as ever, and an available project that lacks the column makes no difference.
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_column_nobody_can_judge_is_left_open() {
        let d = tempfile::tempdir().unwrap();
        let away = "<tyr-query project=\"t/platform\" q='true'/>";
        let open_ones = [
            table("key, code", &[away]),
            table("key, code", &[OURS, away]),
            table("code", &["<tyr-query project=\"t/nobody\" q='true'/>"]),
            table("code", &["<tyr-query q='true' sort=\"size\"/>"]),
            table("code", &["<tyr-ref project=\"t/platform\"/>"]),
            table(
                "code",
                &[OURS, "<tyr-qeury project=\"t/platform\" q='true'/>"],
            ),
        ];
        let judged = [
            (table("key, owner", &[OURS, away]), false),
            (table("key, code", &[OURS]), true),
        ];
        let text = open_ones.concat() + &judged[0].0 + &judged[1].0;
        let dir = vehicle(d.path(), &text);
        std::fs::rename(d.path().join("platform"), d.path().join("gone")).unwrap();
        let known = known(&open(&dir));
        assert_eq!(known.len(), open_ones.len() + 2);
        for (t, (judged, _)) in open_ones.iter().zip(&known) {
            assert_eq!((judged.open, &judged.wrong), (1, &None), "{t}");
        }
        for ((t, wrong), (judged, _)) in judged.iter().zip(&known[open_ones.len()..]) {
            assert_eq!((judged.open, judged.wrong.is_some()), (0, *wrong), "{t}");
        }
    }

    /// <tyr-item id="2580d612-d8cb-4ed5-b1c5-1c18dd055199" type="unittest">
    /// A heading is the name of the project asked, not of the one that shows it; two names stand
    /// both, in the order asked, and names that differ in style alone once. In both directions.
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_heading_is_the_name_of_the_projects_asked() {
        let d = tempfile::tempdir().unwrap();
        let text = [
            table("grade, key", &[THEIRS]),
            table("grade, key", &[OURS]),
            table("grade, test_field", &[THEIRS, OURS]),
            table("grade, test_field", &[OURS, THEIRS]),
            // Of one that cannot be asked nothing is known.
            table(
                "key, grade",
                &["<tyr-query project=\"t/nobody\" q='true'/>"],
            ),
        ];
        let dir = vehicle(d.path(), &text.concat());
        // The vehicle writes names in its own style.
        let model = std::fs::read_to_string(dir.join("tyr-model.yaml")).unwrap();
        let model = format!("display: {{names: title}}\n{model}").replace(
            "{name: key, type: string,",
            "{name: key, label: Vehicle no., type: string,",
        );
        std::fs::write(dir.join("tyr-model.yaml"), model).unwrap();
        let headings: Vec<Vec<String>> = known(&open(&dir)).into_iter().map(|k| k.1).collect();
        assert_eq!(
            headings,
            [
                ["Safety grade", "Key"],
                ["Paint grade", "Vehicle no."],
                ["Safety grade / Paint grade", "Test field"],
                ["Paint grade / Safety grade", "Test Field"],
                ["Key", "Grade"],
            ]
        );
        for (dir, want) in [
            ("vehicle", "Safety grade / Paint grade"),
            ("platform", "Paint grade / Safety grade"),
        ] {
            let ws = open(&d.path().join(dir));
            let snap = ws.snapshot();
            let w = snap.world();
            let lists = &w.own().project.lists;
            let li = lists.iter().position(|l| l.file == "table.md").unwrap();
            assert_eq!(columns(&w, 0, li).headings[1], want, "{dir}");
        }
    }

    /// <tyr-item id="5f07bb64-60b7-44d2-a1b8-1dfaf908566c" type="unittest">
    /// Judging the columns of 16 times as many tables is about 16 times the work: each table
    /// looks at its own children alone.
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn many_tables_are_judged_in_one_pass() {
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let make = |n: usize| {
            let one = table(
                "key, status",
                &["<tyr-query project=\"demo/p0\" q='key == \"P0-1\"'/>"],
            );
            let dir = top.join(format!("t{n}"));
            crate::growth::with_projects(&dir, (2, 1), "items:\n  - name: note\n", &one.repeat(n))
        };
        let (small, large) = (make(20), make(320));
        let judge = |ws: &Workspace, n: usize| {
            let snap = ws.snapshot();
            let w = snap.world();
            let all = all_children(w.own().project);
            assert_eq!(all.len(), n);
            for (li, of) in all.iter().enumerate() {
                assert_eq!(columns_of(&w, 0, li, of).1, Judged::default());
            }
        };
        let g = crate::growth::growth(20, || judge(&small, 20), || judge(&large, 320));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
