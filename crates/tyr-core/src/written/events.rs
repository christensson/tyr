//! What a run's events say, in a report: the open rows in its first lines, and the tables of
//! counts.

use crate::api::events::tables::{GroupTable, run_tables, target_table, through_table};
use crate::api::events::words::below_words;
use crate::api::events::{EXCUSED, OpenRow, RESULTS_ABOVE, Through, TypeSection, Verdict};

impl GroupTable {
    /// As a Markdown table, `cell` escaping what it holds.
    fn markdown(&self, cell: impl Fn(&str) -> String) -> String {
        let line = |r: &[String]| {
            let cells: Vec<String> = r.iter().map(|c| cell(c)).collect();
            format!("| {} |\n", cells.join(" | "))
        };
        let rule: String = (0..self.rows[0].len())
            .map(|c| if c < self.fields { "---|" } else { "---:|" })
            .collect();
        let mut title = self.title.clone();
        title[..1].make_ascii_uppercase();
        let mut out = format!("{}:\n\n{}|{rule}\n", cell(&title), line(&self.rows[0]));
        self.rows[1..].iter().for_each(|r| out.push_str(&line(r)));
        if let Some(n) = &self.note {
            let mut n = n.clone();
            n[..1].make_ascii_uppercase();
            out.push_str(&format!("\n{n}.\n"));
        }
        out + "\n"
    }
}

/// The runs a result of `t` is expected in, for a report.
pub fn run_groups(t: &TypeSection, cell: impl Fn(&str) -> String + Copy) -> String {
    run_tables(t).iter().map(|r| r.markdown(cell)).collect()
}

/// The items through `x` per value of `by`, for a report.
pub fn through_groups(by: &[String], x: &Through, cell: impl Fn(&str) -> String) -> String {
    through_table(by, x).markdown(cell)
}

/// The targets of `t` per value of `by`, for a report.
pub fn target_groups(by: &[String], t: &TypeSection, cell: impl Fn(&str) -> String) -> String {
    target_table(by, t).markdown(cell)
}

/// The rows of [`crate::api::events::open`] for a report: a line for each item, file and
/// rule, with the targets that keep an item from passing, the first 50 and how many more, but
/// each group with its count; `below`: whether the report lists every item further down.
pub fn open_markdown(
    rows: &[OpenRow],
    below: bool,
    cell: impl Fn(&str) -> String,
    title: impl Fn(&str) -> String,
) -> String {
    const SHOWN: usize = 50;
    let place = match below {
        true => "below",
        false => "in the section `events`",
    };
    let mut out = String::new();
    let mut shown = 0;
    let mut k = 0;
    while let Some(group) = rows.get(k) {
        let held = &rows[k + 1..];
        let held = &held[..held.iter().take_while(|r| r.level > 0).count()];
        k += 1 + held.len();
        // Its items, or its targets where it has none, each with what stands below it.
        let top = held.first().map_or(1, |r| r.level);
        let lines: Vec<&[OpenRow]> = (held.chunk_by(|_, r| r.level > top)).collect();
        // What the model excuses is a rule each, not an item: never left out.
        let n = match group.word == EXCUSED {
            true => lines.len(),
            false => lines.len().min(SHOWN - shown),
        };
        if group.word != EXCUSED {
            shown += n;
        }
        let of = match group.title.is_empty() {
            true => String::new(),
            false => format!(", {}", cell(&group.title)),
        };
        // A target without a result is in no table of the report: each is named here.
        let nowhere = |l: &&[OpenRow]| l[0].level == 2 && l[0].word == Verdict::None.word();
        let all_left = match (n, lines.len()) {
            (0, 1..) if !lines.iter().any(nowhere) => format!(": {place}"),
            _ => String::new(),
        };
        out.push_str(&format!(
            "- {} ({}){of}{all_left}\n",
            cell(&group.word),
            cell(&group.text)
        ));
        let (first, later) = lines.split_at(n);
        let later: Vec<&[OpenRow]> = later.iter().copied().filter(nowhere).collect();
        let named = n + later.len();
        for line in first.iter().chain(&later) {
            let (r, held) = (&line[0], &line[1..]);
            let held: Vec<&OpenRow> = held.iter().filter(|r| r.level == 2).collect();
            // Here no result stands above: the section of the event type has them.
            let mut words = below_words(&held, |t| {
                let why = t.strip_suffix(RESULTS_ABOVE).unwrap_or(t);
                cell(why.strip_suffix("; ").unwrap_or(why))
            });
            let from = if words.is_empty() { "" } else { "← " };
            words.extend((!r.text.is_empty()).then(|| cell(&r.text)));
            let words = words.join("; ");
            let words = match (words.is_empty(), r.file.is_empty(), from) {
                (true, ..) => words,
                (_, false, _) => format!(": {words}"),
                (_, true, "") => format!(" ({words})"),
                (_, true, from) => format!(" {from}{words}"),
            };
            let (name, what) = match r.file.is_empty() {
                true => (cell(&r.name), title(&r.title)),
                false => (cell(&format!("{}:{}", r.file, r.line)), cell(&r.name)),
            };
            // A target says its outcome beside its name, as in the text of `events`.
            let outcome = if r.level == 2 { &r.word } else { "" };
            let what: String = [outcome, &what]
                .into_iter()
                .filter(|w| !w.is_empty())
                .map(|w| format!(" {w}"))
                .collect();
            out.push_str(&format!("  - **{name}**{what}{words}\n"));
        }
        if named > 0 && named < lines.len() {
            out.push_str(&format!("  - and {} more, {place}\n", lines.len() - named));
        }
    }
    out
}
