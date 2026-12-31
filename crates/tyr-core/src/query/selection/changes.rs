//! What a selection item selects now that its written rows do not name, and the other way round
//! (ADR 0047): one answer for `tyr events`, whose rules judge by what is selected now, for `tyr
//! check`, which finds the rows out of date, and for its `--fix`, which writes them.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::{Selecting, Selections};
use crate::graph::{ItemRef, Member, World, key_or_short};
use crate::refs::{Child, Target, query_lines, rows_of, table_current};

/// What came into a selection and went out of it since its rows were written.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Changes {
    /// The keys (or short ids) of the items it selects now that are not written.
    pub came: Vec<String>,
    /// Those written that it does not select now; one that neither this project nor one its
    /// model lists has any more is said to be `(no longer there)`.
    pub went: Vec<String>,
    /// Of tables without a `key` or `id` column, which name nothing: the rows found that are not
    /// written, and those written that are not found.
    pub rows_came: usize,
    pub rows_went: usize,
    /// Why `tyr check --fix` leaves the rows.
    pub waits: Waits,
}

/// How many items a message names; the others are a number.
const NAMED: usize = 10;

impl Changes {
    /// Those of selection item `item` of the opened project; `None` when it is none, or the rows
    /// name what it selects, though a title in them may have changed. Nothing went that is of a
    /// project of which it is not known what the item selects.
    pub fn of(world: &World, item: usize) -> Option<Changes> {
        let sel = Selections::of(world).ok()?;
        let s = sel.items.iter().find(|s| s.item == item)?;
        changes(world, &sel, s)
    }

    /// Whether nothing came or went.
    pub fn is_empty(&self) -> bool {
        self.came.is_empty() && self.went.is_empty() && self.rows_came + self.rows_went == 0
    }

    /// The first [`NAMED`] of what came and what went, and how many more there are. Something
    /// that went is named however much came: it is what a gate loses.
    pub fn named(&self) -> (&[String], &[String], usize) {
        let room = (NAMED / 2).max(NAMED.saturating_sub(self.came.len()));
        let went = self.went.len().min(room);
        let came = self.came.len().min(NAMED - went);
        let more = self.came.len() - came + self.went.len() - went;
        (&self.came[..came], &self.went[..went], more)
    }

    /// In words, as a message puts them in brackets: `+L-5, −L-3 (no longer there)`.
    pub fn words(&self) -> String {
        let (came, went, more) = self.named();
        words(came, went, (self.rows_came, self.rows_went), more)
    }

    /// Of these, what `after` has no more: what was written between the two.
    pub fn without(self, after: &Changes) -> Changes {
        let not_in = |mut now: Vec<String>, after: &[String]| {
            let after: HashSet<&String> = after.iter().collect();
            now.retain(|k| !after.contains(k));
            now
        };
        Changes {
            came: not_in(self.came, &after.came),
            went: not_in(self.went, &after.went),
            rows_came: self.rows_came.saturating_sub(after.rows_came),
            rows_went: self.rows_went.saturating_sub(after.rows_went),
            waits: self.waits,
        }
    }
}

/// What came, what went, `rows` that no key names (found and not written, written and not found)
/// and how many `more` items there are, in words.
pub fn words(came: &[String], went: &[String], rows: (usize, usize), more: usize) -> String {
    let mut words: Vec<String> = (came.iter().map(|k| format!("+{k}")))
        .chain(went.iter().map(|k| format!("−{k}")))
        .collect();
    if let (Some(last), 1..) = (words.last_mut(), more) {
        *last += &format!(" and {more} more");
    }
    for (n, one, many) in [
        (
            rows.0,
            "row found that is not written",
            "rows found that are not written",
        ),
        (
            rows.1,
            "row written that is not found now",
            "rows written that are not found now",
        ),
    ] {
        match n {
            0 => {}
            1 => words.push(format!("1 {one}")),
            n => words.push(format!("{n} {many}")),
        }
    }
    words.join(", ")
}

/// Whether project `m` has an item that a written cell `c` names: its key, id or short id. Asked
/// of every listed project, so without a look at its items.
fn holds(m: &Member, c: &str) -> bool {
    #[cfg(test)]
    crate::growth::step();
    let short = || c.len() >= 8 && c.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-');
    m.graph.unique_values.contains_key(c)
        || m.graph.by_id.contains_key(c)
        || short() && m.graph.sorted_ids().names_one(c)
}

/// The keys of project `m` that are in no index: of a model whose field `key` need not be unique.
fn other_keys(m: &Member) -> HashSet<String> {
    let model = &m.project.model;
    if !(model.items.iter()).any(|t| t.field("key").is_some_and(|f| !f.unique)) {
        return HashSet::new();
    }
    let key = |x| {
        #[cfg(test)]
        crate::growth::step();
        key_or_short(m.project, x)
    };
    m.project.items.iter().map(key).collect()
}

fn changes(world: &World, sel: &Selections, s: &Selecting) -> Option<Changes> {
    let own = world.own().project;
    let unknown: Vec<&crate::query::Unknown> = (sel.unknown.iter())
        .filter(|u| u.item == Some(s.item))
        .collect();
    let known = |k: usize| !unknown.iter().any(|u| u.concerns(k));
    // Rows of what cannot be asked now name nothing that is found, and may be right.
    let mut all_read = unknown.is_empty();
    let mut waits = Waits::default();
    // What is written: the key (or id) cells of a table's rows and the keys of a query's lines.
    let mut cells: BTreeSet<String> = BTreeSet::new();
    // Of tables without such a column: the rows written that are not so now, those now that are
    // not written, and their items, which are told by these numbers alone.
    let (mut fewer, mut further) = (0, 0);
    let mut unnamed: HashSet<ItemRef> = HashSet::new();
    let mut stale = false;
    let mut projects: HashSet<usize> = s.selected.iter().map(|r| r.project).collect();
    let mut references: Vec<ItemRef> = Vec::new();
    for (li, l) in (own.lists.iter().enumerate()).filter(|(_, l)| l.item == Some(s.item)) {
        let columns = crate::refs::columns(world, 0, li);
        if !columns.names.is_empty() {
            let current = table_current(world, li);
            stale |= !current;
            if !current {
                waits.see(
                    crate::refs::table_waits(world, li),
                    crate::refs::table_left_as_written(world, li),
                );
            }
            let headings = &columns.headings;
            let key = (columns.names.iter()).position(|c| c.trim() == "key" || c.trim() == "id");
            // Where nobody can read what is written, nobody can say what came or went.
            let have = rows_in(&l.content, headings, key)?;
            match key {
                Some(ix) => cells.extend(
                    have.into_iter()
                        .filter_map(|mut r| (ix < r.len()).then(|| r.swap_remove(ix))),
                ),
                // Nothing says which item a row is of: the rows are compared whole.
                None => {
                    let rows = crate::refs::table_rows(world, 0, li);
                    if !current {
                        let now = crate::refs::table_lines(world, l, &columns, &rows);
                        let now = rows_in(&crate::refs::compared(&now), headings, None)?;
                        let mut now_by_row: HashMap<Vec<String>, usize> = HashMap::new();
                        for r in now {
                            *now_by_row.entry(r).or_default() += 1;
                        }
                        for r in have {
                            match now_by_row.get_mut(&r).filter(|n| **n > 0) {
                                Some(n) => *n -= 1,
                                None => fewer += 1,
                            }
                        }
                        further += now_by_row.values().sum::<usize>();
                    }
                    // Its own items alone: another table names those that came into it.
                    unnamed.extend(rows.iter().filter_map(|r| match r {
                        crate::refs::Row::Item(t) => Some(*t),
                        _ => None,
                    }));
                }
            }
        }
        for c in crate::refs::children(own, li) {
            let q = match c {
                Child::Query(q) => &own.queries[q],
                // A reference is written whatever its rows say: it counts as named.
                Child::Ref(r) => {
                    let x = &own.refs[r];
                    match crate::refs::target(world, x) {
                        Target::Found { item, .. } => references.push(item),
                        _ => all_read = false,
                    }
                    continue;
                }
            };
            match q.spec.project.as_deref() {
                None => {
                    projects.insert(0);
                }
                Some(p) => projects.extend(world.index_of(p)),
            }
            if crate::refs::unanswered(world, q).is_some() {
                all_read = false;
            }
            // (A query in a table holds no text.)
            let in_table = l.columns.is_some();
            let lines = q.content.as_deref().unwrap_or_default();
            if !in_table {
                cells.extend(lines.iter().map(|x| key_of_line(x)));
            }
            if q.valid
                && let Ok(rows) = rows_of(world, 0, q)
                && query_lines(world, q, &rows) != lines
            {
                stale = true;
                if !in_table {
                    waits.see(
                        crate::refs::query_waits(world, q),
                        crate::refs::left_as_written(world, q),
                    );
                }
            }
        }
    }
    if !stale {
        return None;
    }
    // The items whose key the written text names, of the projects concerned.
    let mut named: HashSet<ItemRef> = references.into_iter().collect();
    let mut keys: HashMap<ItemRef, String> = HashMap::new();
    let mut found: HashSet<&String> = HashSet::new();
    for &k in &projects {
        let Some(m) = world.member(k) else { continue };
        for (i, x) in m.project.items.iter().enumerate() {
            #[cfg(test)]
            crate::growth::step();
            let r = ItemRef {
                project: k,
                item: i,
            };
            let key = key_or_short(m.project, x);
            // (By the short id one was written that had no key yet.)
            let cell =
                (cells.get(&key).or_else(|| cells.get(&x.id))).or_else(|| cells.get(x.short_id()));
            found.extend(cell);
            if cell.is_some() {
                named.insert(r);
            }
            keys.insert(r, key);
        }
    }
    let name = |r: &ItemRef| keys.get(r).cloned().unwrap_or_default();
    let mut added: Vec<String> = (s.selected.iter())
        .filter(|r| !named.contains(r) && !unnamed.contains(r))
        .map(name)
        .collect();
    let mut removed: Vec<String> = (named.iter())
        .filter(|r| !s.selected.contains(r) && known(r.project))
        .map(name)
        .collect();
    if all_read {
        // One of another project is of a query taken out.
        let listed = crate::users::Listed::new(world);
        let others: Vec<Member> = (0..world.members.len())
            .filter(|k| !projects.contains(k) && listed.sees(*k))
            .filter_map(|k| world.member(k))
            .collect();
        // (Gathered once, and only for a cell that no index has.)
        let keys = std::cell::OnceCell::new();
        let elsewhere = |c: &str| {
            others.iter().any(|m| holds(m, c))
                || (keys.get_or_init(|| others.iter().flat_map(other_keys).collect::<HashSet<_>>()))
                    .contains(c)
        };
        removed.extend(
            (cells.iter())
                .filter(|c| !found.contains(c))
                .map(|c| match elsewhere(c) {
                    true => c.clone(),
                    false => format!("{c} (no longer there)"),
                }),
        );
    }
    added.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    removed.sort_by(|a, b| crate::refs::natural_cmp(a, b));
    let changes = Changes {
        came: added,
        went: removed,
        rows_came: further,
        // (While something is not read, the rows written may be right.)
        rows_went: if all_read { fewer } else { 0 },
        waits,
    };
    // Rows rewritten for another reason (a title changed) are `stale-table` in check.
    (!changes.is_empty()).then_some(changes)
}

/// Why `tyr check --fix` leaves the rows of a selection as they are written.
#[derive(Debug, Default, Clone, Copy, PartialEq)]
pub enum Waits {
    #[default]
    No,
    /// The copy asked is not the version the model names.
    Version,
    /// What a query or reference names is not there, or cannot be read.
    Name,
}

impl Waits {
    /// Takes in a text that waits (`any`), and whether it does so for what it names.
    fn see(&mut self, any: bool, name: bool) {
        match (any, name) {
            (true, true) => *self = Waits::Name,
            (true, false) if *self == Waits::No => *self = Waits::Version,
            _ => {}
        }
    }
}

/// The rows of a table's text `lines`, as [`crate::refs::table_lines`] writes them under
/// `headings`: of a pipe table, a grid with a line of dashes, or records. The cell of column
/// `full` is never empty. `None` where they are records that cannot be told apart from their
/// values, under headings that were renamed since.
fn rows_in(lines: &[String], headings: &[String], full: Option<usize>) -> Option<Vec<Vec<String>>> {
    let lines: Vec<&str> = (lines.iter().map(|l| l.as_str()))
        // (A tag that is not read is taken for text.)
        .filter(|l| !l.starts_with("```") && !l.starts_with("<tyr-"))
        .collect();
    let Some(first) = lines.first() else {
        return Some(Vec::new());
    };
    // Below the headings and their rule.
    let body = lines.get(2..).unwrap_or_default();
    if first.starts_with('|') {
        let rows = (body.iter().filter_map(|l| cells_of(l))).map(|mut r| {
            // (After the last `|` there is nothing.)
            r.truncate(headings.len());
            r
        });
        return Some(rows.collect());
    }
    // A grid has a rule of dashes for each column, at least as wide as its heading.
    let rule = lines.get(1).copied().unwrap_or_default();
    let widths: Vec<usize> = rule.split_whitespace().map(str::len).collect();
    let grid = rule.chars().all(|c| c == '-' || c == ' ')
        && (widths.len() > 1 || widths.len() == 1 && rule.len() >= first.chars().count());
    if grid {
        return Some(body.iter().map(|l| grid_row(l, &widths, full)).collect());
    }
    if let Some(rows) = records_in(&lines, headings.len()) {
        return Some(rows);
    }
    // By the headings of now: also with a column more or less than was written.
    let starts = |l: &str, h: &String| {
        l.strip_prefix(h.as_str())
            .is_some_and(|r| r.starts_with(':'))
    };
    if !headings.first().is_some_and(|h| starts(first, h)) {
        return None;
    }
    let rows: Vec<Vec<String>> = (lines.split(|l| *l == "---"))
        .map(|record| {
            let mut row: Vec<String> = Vec::new();
            for l in record {
                match headings.get(row.len()).filter(|h| starts(l, h)) {
                    Some(h) => row.push(l[h.len() + 1..].trim().to_string()),
                    None => {
                        if let Some(v) = row.last_mut() {
                            v.extend([" ", l]);
                        }
                    }
                }
            }
            row.iter().map(|c| label(c)).collect()
        })
        .collect();
    let all = full.is_none_or(|ix| rows.iter().all(|r| ix < r.len()));
    all.then_some(rows)
}

/// The rows of a table's text written as records of `n` lines `Heading: value`, by where the
/// values start, whatever the headings read: another project may have given its field a new
/// name since. The headings are the lines' starts that every record has. `None` where those are
/// not `n`: a value wrapped to a line that ends in `:` can look like one.
fn records_in(lines: &[&str], n: usize) -> Option<Vec<Vec<String>>> {
    // A line's heading and value when values start at `at`; a value may be empty.
    let split = |l: &str, at: usize| -> Option<(String, String)> {
        let chars: Vec<char> = l.chars().collect();
        let head: String = chars[..at.min(chars.len())].iter().collect();
        let blank = chars.len() < at || chars[at - 1] == ' ';
        let head = head.trim_end();
        let starts = blank && chars.get(at) != Some(&' ') && head.ends_with(':');
        let value = || chars.get(at..).unwrap_or_default().iter().collect();
        starts.then(|| (head.to_string(), value()))
    };
    let records: Vec<&[&str]> = lines.split(|l| *l == "---").collect();
    let read = |at: usize| -> Option<Vec<Vec<String>>> {
        let heads_of = |record: &[&str]| -> Vec<String> {
            let heads = record.iter().filter_map(|l| split(l, at));
            heads.map(|(h, _)| h).collect()
        };
        let mut heads = heads_of(records.first()?);
        for record in &records[1..] {
            let these: HashSet<String> = heads_of(record).into_iter().collect();
            heads.retain(|h| these.contains(h));
        }
        if heads.len() != n {
            return None;
        }
        (records.iter())
            .map(|record| {
                let mut row: Vec<String> = Vec::new();
                for l in *record {
                    match split(l, at).filter(|(h, _)| heads.get(row.len()) == Some(h)) {
                        Some((_, v)) => row.push(v),
                        None => row.last_mut()?.extend([" ", l]),
                    }
                }
                (row.len() == n).then(|| row.iter().map(|c| label(c)).collect())
            })
            .collect()
    };
    // The longest heading has one blank before its value: no other place fits every line.
    let places: BTreeSet<usize> = (records.first()?.iter())
        .flat_map(|l| {
            let chars: Vec<char> = l.chars().collect();
            (1..chars.len())
                .filter(|&i| chars[i - 1] == ':' && chars[i] == ' ')
                .map(|i| i + 1)
                .collect::<Vec<_>>()
        })
        .collect();
    places.into_iter().find_map(read)
}

/// The cells of row `line` of a grid with columns of `widths`, two spaces apart. The scan
/// trims lines, so a row whose first cells are empty starts further left: by the first shift
/// at which the gaps between the columns are blank and cell `full` is not.
fn grid_row(line: &str, widths: &[usize], full: Option<usize>) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let cut = |lead: usize| -> Option<Vec<String>> {
        let mut cells = vec![String::new(); lead];
        let mut at = 0;
        for w in &widths[lead..] {
            let end = (at + w).min(chars.len());
            cells.push(label(&chars[at.min(end)..end].iter().collect::<String>()));
            let gap = &chars[end..(end + 2).min(chars.len())];
            if gap.iter().any(|c| *c != ' ') {
                return None;
            }
            at += w + 2;
        }
        full.and_then(|ix| cells.get(ix))
            .is_none_or(|c| !c.is_empty())
            .then_some(cells)
    };
    (0..widths.len()).find_map(cut).unwrap_or_default()
}

/// The cells of a pipe table's row `line` as text: without the link around one
/// (`[KEY](…)`) and what Markdown escapes.
fn cells_of(line: &str) -> Option<Vec<String>> {
    let row = line.trim().strip_prefix('|')?;
    let mut cells = vec![String::new()];
    let mut escaped = false;
    for c in row.chars() {
        match c {
            '|' if !escaped => cells.push(String::new()),
            _ => cells.last_mut()?.push(c),
        }
        escaped = c == '\\' && !escaped;
    }
    Some(cells.iter().map(|c| label(c)).collect())
}

/// The key a line of a query's text starts with: `- [KEY: Title](…)` or `- KEY`.
fn key_of_line(line: &str) -> String {
    let text = label(line.trim().strip_prefix("- ").unwrap_or(line));
    match text.split_once(": ") {
        Some((key, _)) => key.to_string(),
        None => text,
    }
}

/// `cell` without the link around it and the escapes of Markdown.
fn label(cell: &str) -> String {
    let cell = cell.trim();
    let text = match cell.strip_prefix('[').and_then(|c| c.split_once("](")) {
        Some((text, _)) => text,
        None => cell,
    };
    let mut out = String::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        out.extend(match c {
            '\\' => chars.next(),
            c => Some(c),
        });
    }
    (out.replace("&lt;", "<").replace("&gt;", ">")).replace("&amp;", "&")
}

#[cfg(test)]
mod tests {
    fn read(lines: &[String], headings: &[String], full: Option<usize>) -> Vec<Vec<String>> {
        super::rows_in(lines, headings, full).unwrap()
    }

    /// <tyr-item id="5a1c7e30-2b94-4d6f-8e07-c3f9a1d2b684" type="unittest">
    /// The rows of a table's text are read as they were written, as a pipe table, a grid and
    /// records: a `|` and a tag in a value, an empty cell first in a row, a wrapped value,
    /// one column alone, a text fence.
    /// <tyr-link type="verifies" target="e97dbbdd-2ed5-4d08-b739-b12a33c290a2"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rows_as_they_were_written() {
        let s = |x: &[&str]| -> Vec<String> { x.iter().map(|x| x.to_string()).collect() };
        let headings = s(&["Status", "Key", "Title"]);
        let rows = vec![s(&["open", "A-1", "One thing"]), s(&["", "A-20", ""])];
        let lines = crate::refs::compared(&crate::refs::grid(&headings, &rows, false));
        assert_eq!(read(&lines, &headings, Some(1)), rows);
        let lines = crate::refs::grid(&headings, &rows, true);
        assert_eq!(read(&lines, &headings, Some(1)), rows);
        let records = s(&[
            "```text",
            "Status: open",
            "Key:    A-1",
            "Title:  One",
            "thing",
            "---",
            "Status:",
            "Key:    A-20",
            "Title:",
            "```",
        ]);
        assert_eq!(read(&records, &headings, Some(1)), rows);
        let one = s(&["Key"]);
        let rows = vec![s(&["A-1"]), s(&["B|<tyr-ref>"])];
        assert_eq!(
            read(
                &s(&["Key: A-1", "---", "Key: B|&lt;tyr-ref>"]),
                &one,
                Some(0)
            ),
            rows
        );
        assert_eq!(
            read(
                &s(&["Key", "--------------", "A-1", "B|&lt;tyr-ref>"]),
                &one,
                Some(0)
            ),
            rows
        );
        assert_eq!(
            read(
                &s(&[
                    "| Key |",
                    "| --- |",
                    "| [A-1](a.md) |",
                    "| B\\|&lt;tyr-ref> |"
                ]),
                &one,
                Some(0)
            ),
            rows
        );
        assert_eq!(
            super::cells_of("| [PRD-1](p.md#a) | Replaces \\| PRD-3 |").unwrap()[..2],
            ["PRD-1", "Replaces | PRD-3"]
        );
        assert_eq!(
            super::key_of_line("- [PRD-1: Replaces PRD-3](p.md)"),
            "PRD-1"
        );
        assert_eq!(super::key_of_line("- PRD-1"), "PRD-1");
    }

    /// <tyr-item id="bdf1f6e2-41f8-40e3-be81-00212f96617d" type="unittest">
    /// Records are read under headings that were renamed since, by where their values start:
    /// wrapped and empty values, a value that reads like a heading, a heading with a colon, one
    /// column alone. A grid is never taken for records, and records that cannot be told apart
    /// are not read.
    /// <tyr-link type="verifies" target="1c7e82d7-4a42-4809-814b-7b64fa40c887"></tyr-link>
    /// </tyr-item>
    #[test]
    fn records_are_read_under_new_headings() {
        let s = |v: &[&str]| -> Vec<String> { v.iter().map(|x| x.to_string()).collect() };
        let new = s(&["New one", "Number", "Text"]);
        let records = s(&[
            "For: a: low",
            "Key:    A-1",
            "Title:  Title: see",
            "Key: B-2, and more:",
            "---",
            "For: a:",
            "Key:    A-2",
            "Title:",
        ]);
        let rows = [
            s(&["low", "A-1", "Title: see Key: B-2, and more:"]),
            s(&["", "A-2", ""]),
        ];
        assert_eq!(read(&records, &new, Some(1)), rows);
        let one = s(&["Number"]);
        let keys = [s(&["A-1"]), s(&["A-2"])];
        assert_eq!(
            read(&s(&["Key: A-1", "---", "Key: A-2"]), &one, Some(0)),
            keys
        );
        for (grid, heads, rows) in [
            (s(&["Key: x", "------", "A-1", "A-2"]), &one, &keys[..]),
            (
                s(&["No.: a  T: b", "------  ----", "A-1     x: y"]),
                &s(&["K", "T"]),
                &[s(&["A-1", "x: y"])],
            ),
        ] {
            assert_eq!(read(&grid, heads, Some(0)), rows);
        }
        // A value wrapped to a last line that ends in a colon.
        let wrapped = s(&["Key:   A-1", "Title: In a", "fog:"]);
        let other = s(&["---", "Key:   A-2", "Title: b"]);
        let (new, old) = (s(&["Number", "Text"]), s(&["Key", "Title"]));
        let first = s(&["A-1", "In a fog:"]);
        let two = [wrapped.clone(), other].concat();
        assert_eq!(read(&two, &new, Some(0)), [first.clone(), s(&["A-2", "b"])]);
        // Alone, it may be a heading: read by the headings it was written under, or not at all.
        assert_eq!(read(&wrapped, &old, Some(0)), [first]);
        assert_eq!(super::rows_in(&wrapped, &new, Some(0)), None);
    }

    /// <tyr-item id="7e0b5c93-d2a8-4f16-8b4d-a6c1f39e2705" type="unittest">
    /// A written row that the selected product has no more is looked up in every other listed
    /// project, without a look at their items: with 16 times as many projects, each with 16 times
    /// as many items, the work grows as one project does, not as all of them.
    /// <tyr-link type="verifies" target="c8e4df6c-c4d1-46e9-9835-c02f00b10ec8"></tyr-link>
    /// </tyr-item>
    #[test]
    fn a_row_that_is_gone_is_looked_up_in_every_project() {
        use crate::api::Workspace;
        let model = "items:\n  - {name: scope, selection: true}\n";
        let d = tempfile::tempdir().unwrap();
        let top = crate::store::canonical(d.path()).unwrap();
        let text = "<tyr-item id=\"ffff0000-0000-4000-8000-0000000000d1\" type=\"scope\">\nPart\n\n<tyr-table columns=\"key\">\n<tyr-query project=\"demo/p0\" q='key == \"P0-1\"'/>\n\n| Key |\n| --- |\n| P0-1 |\n| P1-3 |\n| GONE-1 |\n\n</tyr-table>\n</tyr-item>\n";
        let make = |n, others| crate::growth::with_projects(&top, (n, others), model, text);
        let (small, large) = (make(20, 1), make(320, 16));
        let changes = |ws: &Workspace| {
            let changes = super::Changes::of(&ws.snapshot().world(), 0).unwrap();
            assert_eq!(changes.words(), "−GONE-1 (no longer there), −P1-3");
        };
        let g = crate::growth::growth(20, || changes(&small), || changes(&large));
        assert!(g.ratio() < crate::growth::LIMIT, "{g}");
    }
}
