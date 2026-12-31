//! The line above a table with queries: how many items they find, in which project, and by what
//! condition ([`Caption`]), in the same words in every front end. A query without an answer finds
//! "not known", never nothing (ADR 0047), and a table asked several things says how many more.

use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::{
    Child, QueryError, QuerySpec, children, column_problem, query_project, refusal, rows_of,
    table_current, target_in, unread_tag, writes_rows,
};
use crate::graph::{ItemRef, World};
use crate::scan::Project;

/// What the queries of a table ask and find.
#[derive(
    Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
pub struct Caption {
    /// How many items its queries find: `4 items`, `nothing found`, `not known`.
    pub finds: String,
    /// What the first asks, or the first without an answer: `demo/lamp where type == "req"`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub asks: String,
    /// What else gives it rows: `and 1 more query and 2 rows by reference`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub more: String,
}

/// A query of a table and its answer.
pub(super) struct Asked {
    /// `None`: its attributes are not well formed.
    pub spec: Option<QuerySpec>,
    pub found: Result<Vec<ItemRef>, Unknown>,
}

/// Why a query has no answer, and whether that is said below the table.
pub(super) struct Unknown {
    pub why: String,
    pub said: bool,
}

impl Asked {
    /// Query `spec` of project `k`, which found `rows`. One that asks for what cannot be there
    /// has no answer, whatever it finds, and nothing below the table says so.
    pub(super) fn new(
        w: &World,
        k: usize,
        spec: QuerySpec,
        rows: Result<Vec<ItemRef>, QueryError>,
    ) -> Asked {
        let found = match rows {
            Err(e) => Err(Unknown {
                why: e.message(),
                said: true,
            }),
            Ok(rows) => match refusal(w, k, &spec) {
                Some(why) => Err(Unknown { why, said: false }),
                None => Ok(rows),
            },
        };
        Asked {
            spec: Some(spec),
            found,
        }
    }

    pub(super) fn malformed() -> Asked {
        Asked {
            spec: None,
            found: Err(Unknown {
                why: "its attributes are not well formed".into(),
                said: true,
            }),
        }
    }
}

impl Caption {
    /// Of a table with the queries `asked`, `named` rows by reference, and a tag that is not read
    /// (`unread`); `None` without a query.
    pub(super) fn new(asked: &[Asked], named: usize, unread: bool) -> Option<Caption> {
        let first = asked
            .iter()
            .find(|a| a.found.is_err())
            .or_else(|| asked.first())?;
        let found: HashSet<ItemRef> = (asked.iter())
            .filter_map(|a| a.found.as_ref().ok())
            .flatten()
            .copied()
            .collect();
        let items = |n: usize| format!("{n} item{}", if n == 1 { "" } else { "s" });
        let mut finds = match (first.found.is_err() || unread, found.len()) {
            (true, 0) => "not known".to_string(),
            (true, n) => format!("{}, the rest not known", items(n)),
            (false, 0) => "nothing found".to_string(),
            (false, n) => items(n),
        };
        let why = match &first.found {
            Err(u) => (!u.said).then_some(u.why.as_str()),
            Ok(_) => unread.then_some("a tag in the table is not read (see tyr check)"),
        };
        if let Some(why) = why {
            finds.push_str(": ");
            finds.push_str(why.lines().next().unwrap_or_default().trim_end());
        }
        let asks = first.spec.as_ref().map(asks).unwrap_or_default();
        let count = |n: usize, one: &str, many: &str| {
            (n > 0).then(|| format!("and {n} {}", if n == 1 { one } else { many }))
        };
        // Another project than the one named is never left unsaid.
        let of = |a: &Asked| a.spec.as_ref().map(|s| s.project.clone());
        let mut into: Vec<String> = Vec::new();
        for p in asked
            .iter()
            .filter_map(of)
            .filter(|p| Some(p) != of(first).as_ref())
        {
            let p = p.unwrap_or_else(|| "this project".into());
            if !into.contains(&p) {
                into.push(p);
            }
        }
        let into = match into.is_empty() {
            true => String::new(),
            false => format!(" (also {})", into.join(", ")),
        };
        let more = [
            count(asked.len() - 1, "more query", "more queries").map(|q| q + &into),
            count(named, "row by reference", "rows by reference"),
        ];
        Some(Caption {
            finds,
            asks,
            more: more.into_iter().flatten().collect::<Vec<_>>().join(" "),
        })
    }

    /// The line, whole.
    pub fn whole(&self) -> String {
        self.line(usize::MAX)
    }

    /// The line in `width` characters where that can be: what it asks is cut at the end of a
    /// word, never within a value, and shows it by `…`; nothing else is.
    pub fn line(&self, width: usize) -> String {
        let rest = [&self.finds, &self.more].map(|p| match p.chars().count() {
            0 => 0,
            n => n + 3,
        });
        let asks = cut(&self.asks, width.saturating_sub(rest.iter().sum()));
        let parts = [self.finds.as_str(), &asks, &self.more];
        let parts: Vec<&str> = parts.into_iter().filter(|p| !p.is_empty()).collect();
        parts.join(" · ")
    }
}

/// What a query asks, in words.
fn asks(spec: &QuerySpec) -> String {
    let mut words = Vec::new();
    if let Some(n) = spec.limit {
        words.push(format!("at most {n}"));
    }
    if let Some(p) = &spec.project {
        words.push(match words.is_empty() {
            true => p.clone(),
            false => format!("of {p}"),
        });
    }
    // Where a line ends counts after a comment.
    let end = if spec.q.contains("//") { " ⏎ " } else { " " };
    let q = spec.q.replace("\r\n", "\n").replace(['\n', '\r'], end);
    words.push(format!("where {}", q.replace('\t', " ")));
    words.join(" ")
}

/// `asks` in `width` characters, cut at the end of a word outside quotes; which project it asks
/// is always whole.
fn cut(asks: &str, width: usize) -> String {
    if asks.chars().count() <= width {
        return asks.to_string();
    }
    let start = asks.find("where ").map_or(0, |at| at + "where".len());
    let (mut end, mut quote, mut escaped) = (start, None, false);
    for (n, (at, c)) in asks.char_indices().enumerate() {
        // Room for a blank and the `…`.
        if n + 2 > width {
            break;
        }
        match quote {
            Some(_) if escaped => escaped = false,
            Some(_) if c == '\\' => escaped = true,
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c == '"' || c == '\'' => quote = Some(c),
            None if c == ' ' && at > end => end = at,
            None => {}
        }
    }
    format!("{} …", asks[..end].trim_end())
}

/// The queries of table `li` of project `k`, in order, with their answers.
fn asked(w: &World, k: usize, li: usize) -> Vec<Asked> {
    let Some(m) = w.member(k) else {
        return Vec::new();
    };
    (children(m.project, li).into_iter())
        .filter_map(|c| match c {
            Child::Query(q) => Some(&m.project.queries[q]),
            Child::Ref(_) => None,
        })
        .map(|q| match q.valid {
            true => Asked::new(w, k, q.spec.clone(), rows_of(w, k, q)),
            false => Asked::malformed(),
        })
        .collect()
}

/// The line above table `li` of project `k`, whose rows are shown as they are now; `None`
/// where it has no query.
pub fn caption(w: &World, k: usize, li: usize) -> Option<Caption> {
    Caption::new(&asked(w, k, li), named(w, k, li), unread(w, k, li))
}

/// The rows of table `li` of project `k` that its references give.
fn named(w: &World, k: usize, li: usize) -> usize {
    let project = w.member(k).map(|m| m.project);
    let refs = project.iter().flat_map(|p| &p.refs);
    refs.filter(|r| r.list == Some(li))
        .filter(|r| {
            let t = target_in(w, k, &r.target, r.project.as_deref());
            !matches!(t, super::Target::Missing)
        })
        .count()
}

fn unread(w: &World, k: usize, li: usize) -> bool {
    w.member(k).is_some_and(|m| {
        let l = &m.project.lists[li];
        unread_tag(m.project, &l.file, l.line..=l.end_line).is_some()
    })
}

const AS_WRITTEN: &str = "the rows below are as last written";

/// What a front end that shows a text's rows as they are written says above a table of it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Written {
    /// The item the table is in, by its id.
    pub item: String,
    /// What it holds, by which it is known in the text ([`table_key`]).
    pub key: String,
    pub caption: Caption,
}

/// The tables with queries in the items of the opened project, for a text whose rows stay as
/// they are written: where those are not the rows of now, the line says it. A failure that the
/// check reports of a query stands below the table there.
pub fn written(w: &World) -> Vec<Written> {
    let own = w.own().project;
    let mut out = Vec::new();
    for (li, l) in own.lists.iter().enumerate() {
        let Some(item) = l.item.filter(|_| l.columns.is_some()) else {
            continue;
        };
        let mut asked = asked(w, 0, li);
        for a in &mut asked {
            let of = a.spec.as_ref().and_then(|s| s.project.as_deref());
            if let Err(u) = &mut a.found {
                u.said = !matches!(query_project(w, 0, of), Err(QueryError::Unavailable(_)));
            }
        }
        let refs = own.refs.iter().filter(|r| r.list == Some(li)).count();
        let Some(caption) = Caption::new(&asked, named(w, 0, li), unread(w, 0, li)) else {
            continue;
        };
        let rows = match writes_rows(w, l.item, &l.file, l.line) {
            false => Some("no rows are written here (write_results: false)"),
            // (With a wrong column its text stays, whatever its queries find.)
            true if column_problem(w, li).is_none() && table_current(w, li) => None,
            // Nor are they to be written while a query has no answer.
            true if l.content.is_empty() => (asked.iter())
                .all(|a| a.found.is_ok())
                .then_some("its rows are not written yet"),
            true => Some(AS_WRITTEN),
        };
        out.push((
            rows,
            Written {
                item: own.items[item].id.clone(),
                key: table_key(asked.iter().map(|a| a.spec.as_ref()), refs),
                caption,
            },
        ));
    }
    each_true(out)
}

/// `all` with what is said of the rows in the line. Tables of one item that hold the same are not
/// told apart in its text, so what stands above one is true of each: rows as last written where
/// they are not in the same state, and no line where the queries themselves are said other things of.
fn each_true(all: Vec<(Option<&str>, Written)>) -> Vec<Written> {
    let mut out: Vec<(Option<&str>, Written, bool)> = Vec::new();
    let mut at: HashMap<(String, String), usize> = HashMap::new();
    for (rows, w) in all {
        match at.entry((w.item.clone(), w.key.clone())) {
            Entry::Vacant(e) => {
                e.insert(out.len());
                out.push((rows, w, true));
            }
            Entry::Occupied(e) => {
                let first = &mut out[*e.get()];
                first.2 &= first.1.caption == w.caption;
                if first.0 != rows {
                    first.0 = Some(AS_WRITTEN);
                }
            }
        }
    }
    let said = out.into_iter().filter(|o| o.2).map(|(rows, mut w, _)| {
        if let Some(rows) = rows {
            if !w.caption.more.is_empty() {
                w.caption.more.push_str(" · ");
            }
            w.caption.more.push_str(rows);
        }
        w
    });
    said.collect()
}

/// By what a table is known in a text: what its queries ask, in order (`None`: attributes not
/// well formed), and how many references it holds.
pub fn table_key<'a>(queries: impl Iterator<Item = Option<&'a QuerySpec>>, refs: usize) -> String {
    let mut key = refs.to_string();
    for q in queries {
        key.push('\n');
        if let Some(q) = q {
            let limit = q.limit.unwrap_or_default();
            let project = q.project.as_deref().unwrap_or_default();
            key.push_str(&format!("{project} {limit} {}", q.q));
        }
    }
    key
}

/// The other project that a new query in item `item`, or in document `file` outside its items,
/// most likely asks: the one that every query there asks already. `None`: this one.
pub fn likely_project<'a>(
    project: &'a Project,
    item: Option<usize>,
    file: &str,
) -> Option<&'a str> {
    let mut of = (project.queries.iter())
        .filter(|q| q.item == item && (item.is_some() || q.file == file))
        .map(|q| q.spec.project.as_deref());
    let first = of.next()??;
    let listed = (project.model.externals.iter()).any(|x| x.id == first);
    (listed && of.all(|p| p == Some(first))).then_some(first)
}

/// [`likely_project`] of each place that has one: an item by its id, a document by its file.
pub fn likely_projects(project: &Project) -> BTreeMap<String, String> {
    let places: BTreeSet<_> = (project.queries.iter())
        .map(|q| (q.item, q.file.as_str()))
        .collect();
    (places.into_iter())
        .filter_map(|(item, file)| {
            let p = likely_project(project, item, file)?;
            let place = item.map_or(file, |i| &project.items[i].id);
            Some((place.to_string(), p.to_string()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="892cdd33-a9a5-4d65-8d6a-eadcd745a30a" type="unittest">
    /// The line above a table says how many items its queries find together, each once, and what
    /// the first asks; how many more queries and which other project they ask, and the rows by
    /// reference. With a query without an answer, or a tag that is not read, it says "not known"
    /// or "the rest not known", shows that query, and why where nothing else does; it says
    /// "nothing found" only when every query has an answer. Without a query there is none.
    /// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_line_says_what_a_table_asks_and_finds() {
        let at = |project, item| ItemRef { project, item };
        let ask = |q: &str, project: Option<&str>, limit, found: Result<&[ItemRef], bool>| Asked {
            spec: Some(QuerySpec {
                q: q.into(),
                project: project.map(str::to_string),
                limit,
                sort: Default::default(),
                show: Default::default(),
            }),
            found: found.map(<[_]>::to_vec).map_err(|said| Unknown {
                why: "no such value\n| x".into(),
                said,
            }),
        };
        let line = |asked: &[Asked], named, unread| {
            Caption::new(asked, named, unread).map_or(String::new(), |c| c.whole())
        };
        let (a, b, c) = (at(1, 0), at(1, 1), at(2, 0));
        assert_eq!(line(&[], 2, false), "");
        assert_eq!(
            line(&[ask("x\n&& y", None, None, Ok(&[a]))], 0, false),
            "1 item · where x && y"
        );
        let lamp = || ask("x", Some("demo/lamp"), None, Ok(&[a, b]));
        assert_eq!(
            line(
                &[lamp(), ask("y", Some("demo/lamp"), None, Ok(&[b]))],
                1,
                false
            ),
            "2 items · demo/lamp where x · and 1 more query and 1 row by reference"
        );
        let mixed = [
            lamp(),
            ask("y", Some("demo/oil"), None, Ok(&[c])),
            ask("z", None, None, Ok(&[])),
        ];
        assert_eq!(
            line(&mixed, 2, false),
            "3 items · demo/lamp where x · and 2 more queries (also demo/oil, this project) and 2 rows by reference"
        );
        assert_eq!(
            line(&[ask("x", Some("demo/lamp"), Some(5), Ok(&[]))], 0, false),
            "nothing found · at most 5 of demo/lamp where x"
        );
        // Without an answer.
        assert_eq!(
            line(&[ask("x", None, None, Err(true))], 0, false),
            "not known · where x"
        );
        assert_eq!(
            line(&[ask("x", None, Some(2), Err(false))], 0, false),
            "not known: no such value · at most 2 where x"
        );
        let nothing = || ask("n", None, None, Ok(&[]));
        assert_eq!(
            line(&[nothing(), ask("x", None, None, Err(true))], 0, false),
            "not known · where x · and 1 more query"
        );
        assert_eq!(
            line(
                &[lamp(), ask("x", Some("demo/oil"), None, Err(true))],
                0,
                false
            ),
            "2 items, the rest not known · demo/oil where x · and 1 more query (also demo/lamp)"
        );
        assert_eq!(
            line(&[nothing(), Asked::malformed()], 0, false),
            "not known · and 1 more query (also this project)"
        );
        assert_eq!(
            line(&[nothing()], 0, true),
            "not known: a tag in the table is not read (see tyr check) · where n"
        );
    }

    /// <tyr-item id="072dfe78-5a63-46bb-8661-ff81f0a692ca" type="unittest">
    /// A long query is cut at the end of a word with ` …`, never within a value in quotes, and
    /// the project it asks, the limit, the count and what follows stay whole at any width; one
    /// that fits is not cut.
    /// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_long_query_is_cut_between_words() {
        let asks = "at most 5 of demo/lamp where a == \"b c \\\" d\" && key != 'e f' && n < 100";
        let c = Caption {
            finds: "4 items".into(),
            asks: asks.into(),
            more: "and 1 more query".into(),
        };
        let whole = c.whole();
        assert_eq!(whole, format!("4 items · {asks} · and 1 more query"));
        assert_eq!(c.line(whole.chars().count()), whole);
        let (mut seen, least) = (Vec::new(), c.line(0).chars().count());
        for width in 0..whole.chars().count() {
            let l = c.line(width);
            assert!(l.chars().count() <= width.max(least), "{width}: {l}");
            let cut = l.strip_prefix("4 items · ").unwrap();
            let cut = cut.strip_suffix(" … · and 1 more query").unwrap();
            assert!(
                asks.starts_with(cut) && asks[cut.len()..].starts_with(' '),
                "{l}"
            );
            if seen.last() != Some(&cut.to_string()) {
                seen.push(cut.to_string());
            }
        }
        let words = seen
            .iter()
            .map(|s| s.rsplit("where").next().unwrap().trim());
        let words: Vec<&str> = words.collect();
        assert_eq!(words[..4], ["", "a", "a ==", "a == \"b c \\\" d\""]);
        assert_eq!(
            words.last().unwrap(),
            &"a == \"b c \\\" d\" && key != 'e f' && n <"
        );
    }

    /// <tyr-item id="7f1c1210-4b64-4014-90b2-0e60e844fa80" type="unittest">
    /// For a text whose rows stay as they are written, the line above each table of an item says
    /// when those are not the rows of now, not written yet or kept out of the file, and why a
    /// project's items are not known when it is not there; a table without a query, or outside
    /// every item, has none. Two tables with the same queries are told apart by their
    /// references; where these are as many, the line of both says what is true of each, whichever
    /// comes first, and there is none where they find other things. A comment in a query over
    /// several lines hides nothing after it.
    /// <tyr-link type="verifies" target="4a51276f-6e2a-405c-a5e0-409b21322b83"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_line_says_when_written_rows_are_older() {
        let d = tempfile::tempdir().unwrap();
        let project = |children: &[&str], rows: &str, write: bool| {
            let model = format!(
                "id: demo/a\nwrite_results: {write}\nexternals:\n  - {{id: demo/x, path: no}}\nitems:\n  - name: r\n"
            );
            std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
            let id = "00000000-0000-4000-8000-000000000001";
            let tables: String = (children.iter())
                .map(|c| format!("<tyr-table columns=\"type\">\n{c}\n{rows}</tyr-table>\n\n"))
                .collect();
            let text = format!(
                "<tyr-item id=\"{id}\" type=\"r\">\n\nA.\n\n{tables}</tyr-item>\n\n{tables}"
            );
            std::fs::write(d.path().join("a.md"), text).unwrap();
            let snap = crate::api::Snapshot::load(d.path()).unwrap();
            let all = written(&snap.world());
            assert!(all.iter().all(|t| t.item == id), "{all:?}");
            all
        };
        let one = |child: &str, rows: &str, write| {
            let all = project(&[child], rows, write);
            assert_eq!(all.len(), 1, "{all:?}");
            all[0].caption.whole()
        };
        let q = "<tyr-query q='type == \"r\"'/>";
        let line = "1 item · where type == \"r\"";
        let old = " · the rows below are as last written";
        assert_eq!(one(q, "\n| Type |\n| ---- |\n| r    |\n\n", true), line);
        assert_eq!(
            one(q, "", true),
            format!("{line} · its rows are not written yet")
        );
        assert_eq!(
            one(q, "\n| Type |\n| ---- |\n| s    |\n\n", true),
            line.to_string() + old
        );
        assert_eq!(
            one(q, "", false),
            format!("{line} · no rows are written here (write_results: false)")
        );
        let gone = "<tyr-query q='true' project=\"demo/x\"/>";
        assert_eq!(
            one(gone, "\n| Type |\n| ---- |\n| s    |\n\n", true),
            format!("not known: project demo/x is not available · demo/x where true{old}")
        );
        let none = "not known: project demo/x is not available · demo/x where true";
        assert_eq!(one(gone, "", true), none);
        let named = "<tyr-ref target=\"00000000-0000-4000-8000-000000000001\"/>";
        assert!(project(&[named], "", true).is_empty());
        let two = project(&[q, &format!("{named}\n{q}")], "", true);
        assert_ne!(two[0].key, two[1].key);
        assert!(two[1].caption.more.contains("and 1 row by reference"));
        // One with the rows of now, one with older ones, one without.
        let [new, older] = ["r", "s"].map(|v| format!("{q}\n\n| Type |\n| ---- |\n| {v}    |\n"));
        for tables in [[&new, &older], [&older, &new], [&new, &q.to_string()]] {
            let same = project(&tables.map(String::as_str), "", true);
            assert_eq!(same.len(), 1, "{same:?}");
            assert_eq!(same[0].caption.whole(), line.to_string() + old);
        }
        let same = project(&[&new, &new], "", true);
        assert_eq!((same.len(), same[0].caption.whole()), (1, line.to_string()));
        let gone = "<tyr-ref/>";
        let pair = [named, gone].map(|r| format!("{r}\n{q}"));
        let none = project(&pair.each_ref().map(String::as_str), "", true);
        assert!(none.is_empty(), "{none:?}");
        let lines = "<tyr-query q='type == \"r\" // all\n && true'/>";
        assert!(one(lines, "", true).contains("where type == \"r\" // all ⏎  && true"));
        // With a wrong column nobody writes its rows.
        project(&[&new], "", true);
        let text = std::fs::read_to_string(d.path().join("a.md")).unwrap();
        std::fs::write(
            d.path().join("a.md"),
            text.replace("\"type\">\n<", "\"tpye\">\n<"),
        )
        .unwrap();
        let snap = crate::api::Snapshot::load(d.path()).unwrap();
        let all = written(&snap.world());
        assert_eq!(all[0].caption.whole(), line.to_string() + old);
    }

    /// <tyr-item id="48b2e500-9198-494e-a185-15f261aac7bd" type="unittest">
    /// A new query is offered first the project that every query of the item, or of the document
    /// outside its items, asks already: not one of two, none where one asks this project, and none
    /// that the model does not list.
    /// <tyr-link type="verifies" target="a0f4f068-acc1-4971-9247-dcebd3d1561e"></tyr-link>
    /// <tyr-link type="verifies" target="8253e961-a1c9-41a1-b6ce-8d28bc137833"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_new_query_goes_on_with_the_project_there() {
        let d = tempfile::tempdir().unwrap();
        let model = "id: demo/a\nexternals:\n  - {id: demo/x, path: no}\n  - {id: demo/y, path: no}\nitems:\n  - name: r\n";
        std::fs::write(d.path().join("tyr-model.yaml"), model).unwrap();
        let of = |projects: &[&str]| {
            let queries = projects.iter().map(|p| match *p {
                "" => "<tyr-query q='true'/>\n".to_string(),
                p => format!("<tyr-query q='true' project=\"{p}\"/>\n"),
            });
            let table = format!(
                "<tyr-table columns=\"type\">\n{}</tyr-table>\n",
                queries.collect::<String>()
            );
            let id = "00000000-0000-4000-8000-000000000001";
            let text = format!("<tyr-item id=\"{id}\" type=\"r\">\n\nA.\n\n{table}\n</tyr-item>\n");
            std::fs::write(d.path().join("a.md"), text).unwrap();
            std::fs::write(d.path().join("b.md"), format!("# B\n\n{table}")).unwrap();
            let snap = crate::api::Snapshot::load(d.path()).unwrap();
            let own = snap.world();
            let own = own.own().project;
            let item = likely_project(own, Some(0), "").map(str::to_string);
            assert_eq!(item.as_deref(), likely_project(own, None, "b.md"));
            assert_eq!(likely_project(own, None, "a.md"), None);
            let all = likely_projects(own);
            assert_eq!(
                (all.get(id), all.get("b.md")),
                (item.as_ref(), item.as_ref())
            );
            assert_eq!(all.len(), if item.is_some() { 2 } else { 0 });
            item
        };
        assert_eq!(of(&["demo/x", "demo/x"]).as_deref(), Some("demo/x"));
        for none in [
            &["demo/x", "demo/y"][..],
            &["demo/x", ""],
            &["", "demo/x"],
            &["demo/z"],
            &[],
        ] {
            assert_eq!(of(none), None, "{none:?}");
        }
    }
}
