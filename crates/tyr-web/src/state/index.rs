//! The index of the project's items: what the tree, the lists and the cards show, by id and
//! key.

use super::*;

/// An item as the index keeps it: what the tree, the lists and the cards show, read with
/// `list --select` ([`INDEX_COLUMNS`]). Its text and fields come with `show`, when an item
/// is shown ([`Store::detail`]).
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub key: Option<String>,
    pub ty: String,
    pub title: Option<String>,
    pub file: String,
    pub line: usize,
    pub end_line: Option<usize>,
    /// Its status: its field of that name in any case ([`is_status`]), as the TUI takes it.
    pub status: Option<String>,
    /// Its status is spelled otherwise (`Status`): not the field, column and sort `status`.
    pub status_otherwise: bool,
    pub links: Vec<RowLink>,
    pub hash: String,
    pub obsolete: bool,
    /// Its other unique fields' values, in the order of [`other_names`] and empty where it
    /// has none: with the key, what autolinks leave as written (ADR 0031).
    pub names: Vec<String>,
}

/// An outgoing link: its type and its target's id (`project` set for another project's).
#[derive(Debug, Clone, PartialEq)]
pub struct RowLink {
    pub ty: String,
    pub target: String,
    pub project: Option<String>,
}

/// Whether field `name` is an item's status, shown as its pill: `status` in any case.
pub fn is_status(name: &str) -> bool {
    name.eq_ignore_ascii_case("status")
}

/// What the index reads of each item, in this order; its status too where the model has it.
pub const INDEX_COLUMNS: [&str; 10] = [
    "id", "key", "type", "title", "file", "line", "end_line", "obsolete", "hash", "link_ids",
];

/// The `select` the index is read with: [`INDEX_COLUMNS`], and the status as the model's
/// types spell it (`select` refuses a field the model lacks).
pub fn index_select(model: &Value) -> Vec<String> {
    let mut c: Vec<String> = INDEX_COLUMNS.iter().map(|c| c.to_string()).collect();
    for t in list(&model["items"]) {
        for f in list(&t["fields"]) {
            let n = f["name"].as_str().unwrap_or_default();
            if is_status(n) && !c.iter().any(|c| c == n) {
                c.push(n.to_string());
            }
        }
    }
    c.extend(other_names(model));
    c
}

/// The unique fields the index reads beside the key ([`Row::names`]).
pub fn other_names(model: &Value) -> Vec<String> {
    let mut names = unique_fields(model);
    names.retain(|f| !is_status(f) && !INDEX_COLUMNS.contains(&f.as_str()));
    names
}

/// The values of a list, none of anything else.
fn list(v: &Value) -> &[Value] {
    v.as_array().map_or(&[], Vec::as_slice)
}

/// The names of the model's unique fields, each once, in the model's order. One named as
/// an index column (`status`, `title`, …) is read as that column, not as a name: such a
/// field's values are not left unlinked in the web UI (rare; the core does leave them).
pub fn unique_fields(model: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in list(&model["items"]) {
        for f in list(&t["fields"]) {
            if f["unique"] == true
                && let Some(n) = f["name"].as_str()
                && !out.iter().any(|o| o == n)
            {
                out.push(n.to_string());
            }
        }
    }
    out
}

/// `list --select` as the index reads it.
#[derive(Debug, Default, Deserialize)]
pub struct Selected {
    #[serde(default)]
    pub columns: Vec<String>,
    #[serde(default)]
    pub rows: Vec<Vec<Value>>,
}

impl Selected {
    /// The rows as items. `key` is the key, else the short id (no key then).
    pub fn into_rows(self) -> Vec<Row> {
        let at = |name: &str| self.columns.iter().position(|c| c == name);
        let cols: Vec<Option<usize>> = INDEX_COLUMNS.iter().map(|c| at(c)).collect();
        let status: Vec<usize> = (0..self.columns.len())
            .filter(|&i| is_status(&self.columns[i]))
            .collect();
        let text = |r: &[Value], c: usize| -> Option<String> {
            cols[c]
                .and_then(|i| r.get(i))
                .and_then(Value::as_str)
                .map(str::to_string)
        };
        // Every other column is a unique field (see `index_select`).
        let extra: Vec<usize> = (0..self.columns.len())
            .filter(|i| !cols.contains(&Some(*i)) && !status.contains(i))
            .collect();
        let num = |r: &[Value], c: usize| -> Option<usize> {
            cols[c]
                .and_then(|i| r.get(i))
                .and_then(Value::as_u64)
                .map(|n| n as usize)
        };
        (self.rows.iter())
            .map(|r| {
                let id = text(r, 0).unwrap_or_default();
                let key = text(r, 1).filter(|k| !(id.starts_with(k.as_str()) && k.len() >= 8));
                let links = (cols[9].and_then(|i| r.get(i)).and_then(Value::as_array))
                    .into_iter()
                    .flatten()
                    .filter_map(|l| {
                        let (ty, to) = l.as_str()?.split_once(' ')?;
                        let (project, target) = match to.rsplit_once(':') {
                            Some((p, t)) => (Some(p.to_string()), t.to_string()),
                            None => (None, to.to_string()),
                        };
                        Some(RowLink {
                            ty: ty.to_string(),
                            target,
                            project,
                        })
                    })
                    .collect();
                let st = (status.iter()).find_map(|&i| Some((i, r.get(i)?.as_str()?)));
                Row {
                    status: st.map(|(_, v)| v.to_string()),
                    status_otherwise: st.is_some_and(|(i, _)| self.columns[i] != "status"),
                    key,
                    ty: text(r, 2).unwrap_or_default(),
                    title: text(r, 3).filter(|t| !t.is_empty()),
                    file: text(r, 4).unwrap_or_default(),
                    line: num(r, 5).unwrap_or(0),
                    end_line: num(r, 6),
                    obsolete: (cols[7].and_then(|i| r.get(i)))
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    hash: text(r, 8).unwrap_or_default(),
                    links,
                    names: (extra.iter().map(|&i| r.get(i)))
                        .map(|v| match v {
                            None | Some(Value::Null) => String::new(),
                            Some(v) => tyr_core::graph::value_text(v),
                        })
                        .collect(),
                    id,
                }
            })
            .collect()
    }
}

#[cfg(test)]
impl Row {
    /// An item for tests: in `file` at `line`, with outgoing links `(type, target id)`.
    pub fn test(id: &str, key: &str, file: &str, line: usize, links: &[(&str, &str)]) -> Row {
        Row {
            id: id.into(),
            key: Some(key.into()),
            ty: "req".into(),
            title: Some("Some title".into()),
            file: file.into(),
            line,
            end_line: None,
            status: None,
            status_otherwise: false,
            links: (links.iter())
                .map(|(t, to)| RowLink {
                    ty: t.to_string(),
                    target: to.to_string(),
                    project: None,
                })
                .collect(),
            hash: String::new(),
            obsolete: false,
            names: Vec::new(),
        }
    }
}

/// An item's text and fields at a hash, as `show` gave them.
#[derive(Debug, Clone, PartialEq)]
pub struct Detail {
    pub hash: String,
    pub data: String,
    pub fields: serde_json::Map<String, Value>,
}

impl Detail {
    /// The item's id and detail from a `show` answer.
    pub fn of_show(v: &Value) -> Option<(String, Detail)> {
        Some((
            v["id"].as_str()?.to_string(),
            Detail {
                hash: v["hash"].as_str()?.to_string(),
                data: v["data"].as_str().unwrap_or("").to_string(),
                fields: v["fields"].as_object().cloned().unwrap_or_default(),
            },
        ))
    }
}

impl Row {
    /// The key, else the short id: how tyr names an item.
    pub fn name(&self) -> String {
        self.key.clone().unwrap_or_else(|| self.id[..8].to_string())
    }
    /// The value of its field spelled `status`.
    pub fn listed_status(&self) -> Option<&str> {
        self.status.as_deref().filter(|_| !self.status_otherwise)
    }
    pub fn title(&self) -> String {
        self.title.clone().unwrap_or_default()
    }
}

/// A diagnostic from `check`.
#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
pub struct Diag {
    pub file: String,
    pub line: usize,
    #[serde(default)]
    pub col: usize,
    pub severity: String,
    pub code: String,
    pub message: String,
    #[serde(default)]
    pub item: Option<Value>,
}

/// The gaps an entry of the project's list accepts, as the core gives them to Check
/// (`tyr_core::api::known_gaps::KnownGaps`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub struct KnownGaps {
    pub missing: String,
    pub reason: String,
    /// How many, also where not all are in `items`.
    pub count: usize,
    pub items: Vec<Value>,
}

impl KnownGaps {
    /// Keep the items that `keep` says; false when none is left.
    pub fn retain(&mut self, keep: impl Fn(&Value) -> bool) -> bool {
        self.items.retain(keep);
        self.count = self.items.len();
        !self.items.is_empty()
    }

    /// What is missing and why, in the core's words.
    pub fn said(&self) -> String {
        tyr_core::api::known_gaps::without(&self.missing, &self.reason)
    }
}

/// How many gaps the entries accept.
pub fn known_count(list: &[KnownGaps]) -> usize {
    list.iter().map(|g| g.items.len()).sum()
}

impl Diag {
    /// Its item, `PROJECT:KEY`, when that is another project's, which this one must cover: the
    /// check then names the file as `[PROJECT] path`, none of this project's.
    pub fn of_another(&self) -> Option<String> {
        let (project, _) = self.file.strip_prefix('[')?.split_once("] ")?;
        let item = self.item_name()?;
        item.strip_prefix(project)?.starts_with(':').then_some(item)
    }

    pub fn reported(&self) -> tyr_core::api::left::Reported<'_> {
        let (file, code, message) = (&self.file, &self.code, &self.message);
        tyr_core::api::left::Reported {
            file,
            code,
            message,
        }
    }

    /// How the diagnostic names its item: `check` gives its key, else its short id (an
    /// object, its id). Not an id: resolve it through the index ([`Index::find`]).
    pub fn item_name(&self) -> Option<String> {
        match &self.item {
            Some(Value::String(s)) => Some(s.clone()),
            Some(Value::Object(o)) => o.get("id").and_then(Value::as_str).map(str::to_string),
            _ => None,
        }
    }

    /// Whether the diagnostic is about `row`: named by its key, its id, or (an item
    /// without a key) its short id. One comparison, no look-up in the index.
    pub fn is_about(&self, row: &Row) -> bool {
        let Some(n) = self.item_name() else {
            return false;
        };
        n == row.id
            || match &row.key {
                Some(k) => n == *k,
                None => n.len() >= 8 && row.id.starts_with(&n),
            }
    }
}

/// The queries the check says fail, each with the id of the item it stands in: no lines,
/// which other edits move.
pub fn failing_queries(idx: &Index, diags: &[Diag]) -> Vec<(String, crate::md::QueryFails)> {
    (diags.iter())
        .filter_map(|d| {
            let why = crate::md::query_fails(&d.code, &d.message)?;
            Some((idx.find(&d.item_name()?)?.id.clone(), why))
        })
        .collect()
}

/// The items the check names, by id, each with whether it has an error (else a warning
/// or gap): one look-up per diagnostic, what every row's marks, the item pane and the
/// ready-made filter Problems read. Names the index does not hold by key or id (short
/// ids) are matched as id prefixes in one pass over the items.
pub fn problem_map(idx: &Index, diags: &[Diag]) -> HashMap<String, bool> {
    let mut out: HashMap<String, bool> = HashMap::new();
    let mut short: HashMap<String, bool> = HashMap::new();
    for d in diags {
        let Some(n) = d.item_name() else { continue };
        let err = d.severity == "error";
        match idx.by_key.get(&n).or_else(|| idx.by_id.get(&n)) {
            Some(&i) => *out.entry(idx.rows[i].id.clone()).or_default() |= err,
            None if n.len() >= 8 => *short.entry(n).or_default() |= err,
            None => {}
        }
    }
    if !short.is_empty() {
        // Each short name and the item it is a prefix of: a name of two is not one item's.
        let mut found: HashMap<&str, Option<&str>> = HashMap::new();
        for r in &idx.rows {
            for k in 8..=r.id.len() {
                if let Some((n, _)) = r.id.get(..k).and_then(|p| short.get_key_value(p)) {
                    let e = found.entry(n.as_str()).or_insert(Some(r.id.as_str()));
                    if *e != Some(r.id.as_str()) {
                        *e = None;
                    }
                }
            }
        }
        for (n, id) in found {
            if let Some(id) = id {
                *out.entry(id.to_string()).or_default() |= short[n];
            }
        }
    }
    out
}

/// What names an item of another served project, as autolinks need it (ADR 0031): its
/// unique fields' values and its ids, at a revision.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Names {
    pub project: String,
    pub revision: u64,
    pub values: HashSet<String>,
    pub ids: tyr_core::autolink::Ids,
}

impl Names {
    pub fn of_rows(project: &str, revision: u64, rows: &[Row]) -> Names {
        Names {
            project: project.to_string(),
            revision,
            values: (rows.iter())
                .flat_map(|r| r.key.iter().chain(&r.names))
                .filter(|v| !v.is_empty())
                .cloned()
                .collect(),
            ids: tyr_core::autolink::Ids::new(rows.iter().map(|r| r.id.as_str())),
        }
    }
}

/// Whether `model`, the model of the project shown, lists the project `id` itself: another
/// customer of a product is served too, and nothing is said of it (SW-PROJ-15).
pub fn lists(model: &serde_json::Value, id: &str) -> bool {
    (model["externals"].as_array()).is_some_and(|x| x.iter().any(|e| e["id"] == id))
}

/// Whether `s` names an item of the index's project or one of `others`' (those it lists): a
/// key or another unique value, an id or a short id ([`tyr_core::autolink::names_an_item`],
/// the rule the CLI and the TUI ask). Autolinks leave such a mention as written.
pub fn names_an_item(i: &Index, others: &[Names], s: &str) -> bool {
    tyr_core::autolink::names_an_item(
        s,
        |v| {
            i.by_key.contains_key(v)
                || i.names.contains(v)
                || others.iter().any(|o| o.values.contains(v))
        },
        std::iter::once(i.ids()).chain(others.iter().map(|o| &o.ids)),
    )
}

/// Whether an item of `new` is called otherwise than in `old`, is somewhere else or of another
/// type, or was not there: what a text's references, autolinks and links are drawn by.
pub fn called_otherwise(old: &Index, new: &Index) -> bool {
    let same = |a: &Row, b: &Row| {
        a.id == b.id
            && a.key == b.key
            && a.title == b.title
            && a.names == b.names
            && a.ty == b.ty
            && a.file == b.file
    };
    old.rows.len() != new.rows.len() || (old.rows.iter().zip(&new.rows)).any(|(a, b)| !same(a, b))
}

/// The ids of `old`'s items that `new` lacks.
pub fn gone(old: &Index, new: &Index) -> Vec<String> {
    (old.rows.iter())
        .filter(|r| !r.id.is_empty() && !new.by_id.contains_key(&r.id))
        .map(|r| r.id.clone())
        .collect()
}

/// The project's items, indexed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Index {
    pub rows: Vec<Row>,
    pub by_id: HashMap<String, usize>,
    pub by_key: HashMap<String, usize>,
    /// Link types whose target is downstream (`direction: down`).
    pub down_types: HashSet<String>,
    /// The model's item types in order: the trace tree's roots come by it, then in file
    /// order, as in the TUI.
    pub types: Vec<String>,
    pub revision: u64,
    /// Every document's path, sorted: also those without items (`doc`).
    pub docs: Vec<String>,
    /// Each item's downstream items, in natural order of their names ([`Index::children`]).
    kids: Vec<Vec<usize>>,
    /// Whether an item has an item above it.
    has_up: Vec<bool>,
    /// The values of the items' other unique fields ([`Row::names`]).
    names: HashSet<String>,
    /// The items' ids sorted ([`Index::ids`]).
    ids: tyr_core::autolink::Ids,
    /// Keys items had since the page was opened, each with its item's id: what named one
    /// (the browser's history, a list on its way) still finds it ([`Index::find`]).
    pub(super) renamed: HashMap<String, String>,
}

impl Index {
    pub fn new(mut rows: Vec<Row>, down_types: HashSet<String>, revision: u64) -> Index {
        // In file order, as a refresh of some files leaves them too.
        crate::sort::by(&mut rows, |a, b| {
            (a.file.as_str(), a.line).cmp(&(b.file.as_str(), b.line))
        });
        let mut by_id = HashMap::new();
        let mut by_key = HashMap::new();
        let mut names = HashSet::new();
        for (i, r) in rows.iter().enumerate() {
            // Of two items with one id the first, as links do.
            by_id.entry(r.id.clone()).or_insert(i);
            if let Some(k) = &r.key {
                by_key.insert(k.clone(), i);
            }
            names.extend(r.names.iter().filter(|v| !v.is_empty()).cloned());
        }
        let mut idx = Index {
            by_id,
            by_key,
            down_types,
            types: Vec::new(),
            revision,
            docs: Vec::new(),
            kids: Vec::new(),
            has_up: Vec::new(),
            ids: tyr_core::autolink::Ids::new(rows.iter().map(|r| r.id.as_str())),
            rows,
            names,
            renamed: HashMap::new(),
        };
        idx.kids = idx.compute_children();
        idx.has_up = vec![false; idx.rows.len()];
        for c in idx.kids.iter().flatten() {
            idx.has_up[*c] = true;
        }
        idx
    }

    /// The index after a change: the items `removed` and every item of `files` left out,
    /// `rows` (the items of those files now) put in.
    pub fn apply(
        &self,
        removed: &[String],
        files: &[String],
        rows: Vec<Row>,
        revision: u64,
    ) -> Index {
        let removed: HashSet<&str> = removed.iter().map(String::as_str).collect();
        let files: HashSet<&str> = files.iter().map(String::as_str).collect();
        let kept = (self.rows.iter())
            .filter(|r| !removed.contains(r.id.as_str()) && !files.contains(r.file.as_str()))
            .cloned();
        let mut idx = Index::new(
            kept.chain(rows).collect(),
            self.down_types.clone(),
            revision,
        );
        idx.docs = self.docs.clone();
        idx.types = self.types.clone();
        idx
    }

    /// The items' ids, sorted: an id or a short id in text is the item's (autolinks).
    pub fn ids(&self) -> &tyr_core::autolink::Ids {
        &self.ids
    }

    /// Every document's path, sorted: the documents read with the index, and the files
    /// of its items.
    pub fn files(&self) -> Vec<String> {
        let mut f: Vec<String> = (self.rows.iter().map(|r| r.file.clone()))
            .chain(self.docs.iter().cloned())
            .collect();
        crate::sort::plain(&mut f);
        f.dedup();
        f
    }

    /// The item to show once `id` is gone: the one before it in its file, else the one
    /// after, named by key where it has one.
    pub fn beside(&self, id: &str) -> Option<String> {
        let at = *self.by_id.get(id)?;
        let file = &self.rows[at].file;
        let same = |r: &&Row| &r.file == file && !r.obsolete;
        let before = self.rows[..at].iter().rev().find(same);
        let r = before.or_else(|| self.rows[at + 1..].iter().find(same))?;
        Some(
            r.key
                .clone()
                .filter(|k| !k.is_empty())
                .unwrap_or_else(|| r.id.clone()),
        )
    }

    /// Keep the keys that items of `old`, the index before this one, had.
    pub fn remember_keys(&mut self, old: &Index) {
        self.renamed = old.renamed.clone();
        for r in &old.rows {
            if let Some(k) = &r.key
                && let Some(&i) = self.by_id.get(&r.id)
                && self.rows[i].key.as_ref() != Some(k)
            {
                self.renamed.insert(k.clone(), r.id.clone());
            }
        }
    }

    /// The name now (key, else id) of the item that `name` named by a key it had before;
    /// none for a name that still stands.
    pub fn renamed_to(&self, name: &str) -> Option<String> {
        if self.named(name).is_some() {
            return None;
        }
        let r = self.find(name)?;
        Some(r.key.clone().unwrap_or_else(|| r.id.clone()))
    }

    /// The name now of the item that `name` named in `old`, the index before this one:
    /// its key, else its id. None when `name` still is its name.
    pub fn renamed_from(&self, old: &Index, name: &str) -> Option<String> {
        let was = old.find(name);
        // The key of one whose id is that of an earlier item: it is still there.
        if self
            .find(name)
            .is_some_and(|r| self.found_by(r) == name && r.id != name)
        {
            return None;
        }
        let r = &self.rows[*self.by_id.get(was.map_or(name, |r| r.id.as_str()))?];
        match &r.key {
            Some(k) => (k != name).then(|| k.clone()),
            None => (was?.key.is_some()).then(|| r.id.clone()),
        }
    }

    /// What [`Index::find`] finds `row` of this index by: its id, or for an item whose id is that
    /// of an earlier one its key. One without a key is found as the earlier one.
    pub fn found_by<'a>(&self, row: &'a Row) -> &'a str {
        let first = self.by_id.get(&row.id).map(|&i| &self.rows[i]);
        match &row.key {
            Some(k) if first.is_some_and(|f| !std::ptr::eq(f, row)) => k,
            _ => &row.id,
        }
    }

    /// An item by key, id, unique id prefix (≥ 8) or a key it had since the page was opened.
    pub fn find(&self, name: &str) -> Option<&Row> {
        self.named(name).or_else(|| {
            let i = self.by_id.get(self.renamed.get(name)?)?;
            Some(&self.rows[*i])
        })
    }

    /// [`Index::find`] as the files name items now, without the keys from before: what a
    /// text shows as a reference.
    pub fn named(&self, name: &str) -> Option<&Row> {
        if let Some(&i) = self.by_key.get(name).or_else(|| self.by_id.get(name)) {
            return Some(&self.rows[i]);
        }
        if name.len() >= 8 {
            let mut m = self.rows.iter().filter(|r| r.id.starts_with(name));
            if let (Some(r), None) = (m.next(), m.next()) {
                return Some(r);
            }
        }
        None
    }

    /// The items one link above (upstream) `row`.
    #[cfg(test)]
    pub fn up(&self, row: &Row) -> Vec<usize> {
        let mut v: Vec<usize> = row
            .links
            .iter()
            .filter(|l| !self.down_types.contains(&l.ty))
            .filter_map(|l| self.to(l))
            .collect();
        for (i, r) in self.rows.iter().enumerate() {
            if r.links
                .iter()
                .any(|l| self.leads_to(l, row) && self.down_types.contains(&l.ty))
            {
                v.push(i);
            }
        }
        v.dedup();
        v
    }

    /// The item of this project that `l` leads to: none for a link into another project, one of
    /// whose items may have the id of one here.
    pub fn to(&self, l: &RowLink) -> Option<usize> {
        self.by_id
            .get(&l.target)
            .copied()
            .filter(|_| l.project.is_none())
    }

    /// Whether `l` leads to the item `row` of this project.
    pub fn leads_to(&self, l: &RowLink, row: &Row) -> bool {
        l.target == row.id && l.project.is_none()
    }

    /// Each item's downstream items, by index.
    pub fn children(&self) -> &[Vec<usize>] {
        &self.kids
    }

    /// Whether item `i` has nothing above it: a root of the trace tree.
    pub fn is_root(&self, i: usize) -> bool {
        !self.has_up.get(i).copied().unwrap_or(false)
    }

    /// Each item's children in the trace tree, by link type and then in file order (the
    /// rows' order), as the TUI shows them.
    fn compute_children(&self) -> Vec<Vec<usize>> {
        let mut ch: Vec<Vec<(&str, usize)>> = vec![Vec::new(); self.rows.len()];
        for (i, r) in self.rows.iter().enumerate() {
            for l in &r.links {
                let Some(t) = self.to(l) else {
                    continue;
                };
                if self.down_types.contains(&l.ty) {
                    ch[i].push((&l.ty, t));
                } else {
                    ch[t].push((&l.ty, i));
                }
            }
        }
        ch.into_iter()
            .map(|mut c| {
                crate::sort::plain(&mut c);
                let mut seen = HashSet::new();
                c.into_iter()
                    .map(|(_, k)| k)
                    .filter(|k| seen.insert(*k))
                    .collect()
            })
            .collect()
    }
}

/// A name as [`natural`] compares it.
pub type NaturalKey = Vec<(String, u64)>;

/// The key [`natural`] compares names by: computed once, for sorting many.
pub fn natural_key(s: &str) -> NaturalKey {
    fn parts(s: &str) -> Vec<(String, u64)> {
        let mut out = Vec::new();
        let mut text = String::new();
        let mut num = String::new();
        for c in s.chars() {
            if c.is_ascii_digit() {
                num.push(c);
            } else {
                if !num.is_empty() {
                    out.push((std::mem::take(&mut text), num.parse().unwrap_or(0)));
                    num.clear();
                }
                text.push(c);
            }
        }
        out.push((text, num.parse().unwrap_or(0)));
        out
    }
    parts(s)
}

/// Compare names with numbers in order: SW-2 before SW-10.
pub fn natural(a: &str, b: &str) -> std::cmp::Ordering {
    natural_key(a).cmp(&natural_key(b))
}

#[cfg(test)]
mod tests {
    /// <tyr-item id="7fa1d736-2c87-4ca6-8afa-c89184e72352" type="unittest">
    /// Of the projects served, only those that the model of the one shown lists are read for the
    /// names its autolinks leave as written, and named as where a change came from.
    /// <tyr-link type="verifies" target="d48497a5-428e-4091-8d19-c9c9f3660b80"></tyr-link>
    /// </tyr-item>
    #[test]
    fn the_projects_a_model_lists() {
        let m = serde_json::json!({"externals": [{"id": "x/lib", "path": "../lib"}]});
        assert!(super::lists(&m, "x/lib") && !super::lists(&m, "x/other"));
        assert!(!super::lists(&serde_json::Value::Null, "x/lib"));
    }
}
