//! How far the projects that use this one are, a row each: the lines of their own first pages
//! in short.

use serde_json::{Value, json};

use super::{Part, Row, decided_short};
use crate::api::Workspace;
use crate::api::events::results::Tone;
use crate::api::events::words::count_of;
use crate::api::info::InfoResult;
use crate::diagnostic::Severity;

fn part(tone: Tone, text: String) -> Part {
    Part {
        text,
        tone,
        open: None,
    }
}

/// `n` of something that is to be done, marked where there is any.
fn left(n: usize, tone: Tone, text: String) -> Part {
    part(if n > 0 { tone } else { Tone::Plain }, text)
}

/// How far the project of `info`, a result for `ws`, is, in one row: `sw_req 12 of 41 approved`,
/// `38 of 41 linked`, `5 to review`, `2 errors`. Nothing of a run: files are named for one
/// project alone.
pub fn short(ws: &Workspace, info: &InfoResult) -> Row {
    /// As in the first line of `tyr report`.
    const FIELDS: usize = 3;
    let decided = decided_short(&ws.project().model, &info.progress);
    let more = decided.len().saturating_sub(FIELDS);
    let mut parts: Vec<Part> = (decided.into_iter().take(FIELDS))
        .map(|t| part(Tone::Plain, t))
        .collect();
    if more > 0 {
        parts.push(part(Tone::Plain, format!("and {more} more")));
    }

    let rules: Vec<_> = info.coverage.iter().filter(|r| r.total > 0).collect();
    let (covered, total) = (rules.iter()).fold((0, 0), |(c, t), r| (c + r.covered, t + r.total));
    if total > 0 {
        let what = match rules.len() {
            1 => "linked",
            // An item stands in several rules: no count of items.
            _ => "links in place",
        };
        let mut lacking = rules.iter().filter(|r| r.covered < r.total);
        let tone = match lacking.any(|r| r.severity == Severity::Error && r.known() < r.missing()) {
            true => Tone::Failed,
            false => Tone::Warn,
        };
        let text = format!("{covered} of {total} {what}");
        parts.push(left(total - covered, tone, text));
    }
    if info.check.known_gaps > 0 {
        let text = crate::api::known_gaps::counted(info.check.known_gaps);
        parts.push(part(Tone::Warn, text));
    }
    let unchecked: usize = info.coverage.iter().map(|r| r.unchecked).sum();
    if unchecked > 0 {
        parts.push(part(Tone::Warn, format!("{unchecked} not checked")));
    }
    // Whose links could not be looked at, each once.
    let mut away: Vec<&String> = Vec::new();
    for r in &info.coverage {
        let may_be_in = r.may_be_in.iter().filter(|_| r.covered < r.total);
        away.extend(r.unavailable.iter().chain(may_be_in));
    }
    away.sort();
    away.dedup();
    if !away.is_empty() {
        let away = crate::users::some_of(&away, "and");
        parts.push(part(Tone::Warn, format!("{away} not available")));
    }

    if let Some(r) = &info.review {
        let n = r.suspect + r.unreviewed;
        parts.push(left(n, Tone::Warn, format!("{n} to review")));
    }
    // There also with none: its absence would read as not looked at.
    let (errors, warnings) = (info.check.errors, info.check.warnings);
    parts.push(left(errors, Tone::Failed, count_of(errors, "error")));
    if warnings > 0 {
        parts.push(part(Tone::Warn, count_of(warnings, "warning")));
    }
    Row { parts }
}

/// A project that uses this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsingRow {
    pub id: String,
    pub name: String,
    /// How far it is, or why that is not known.
    pub said: Result<Row, String>,
}

/// Why nothing is counted of a project whose files do not load as they are on disk.
pub const UNREAD: &str = "cannot be read as it is now";
/// Of one that the server reads only as a project another one uses.
pub const NOT_SERVED: &str = "not counted: this web UI does not serve it";

/// Of a listed project that is not available, for the reason `why`: nobody can tell whether it
/// uses this one.
pub fn not_available(why: &str) -> String {
    format!("not available: {why}; it may use this project")
}

impl UsingRow {
    fn to_json(&self) -> Value {
        let mut v = json!({"id": self.id, "name": self.name});
        match &self.said {
            Ok(row) => v["parts"] = row.to_json(),
            Err(why) => v["problem"] = json!(why),
        }
        v
    }

    fn read(v: &Value) -> Option<UsingRow> {
        Some(UsingRow {
            id: v["id"].as_str()?.to_string(),
            name: v["name"].as_str()?.to_string(),
            said: match v.get("problem") {
                Some(why) => Err(why.as_str()?.to_string()),
                None => Ok(Row::read(&v["parts"])?),
            },
        })
    }
}

/// The projects that use this one, some at a time.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Using {
    /// How many there are.
    pub total: usize,
    pub rows: Vec<UsingRow>,
    /// Where the rows after these begin, if there are more.
    pub next: Option<usize>,
}

impl Using {
    /// The most rows of one answer: each may be the first count of its project.
    pub const AT_ONCE: usize = 10;

    pub fn to_json(&self) -> Value {
        let rows: Vec<Value> = self.rows.iter().map(UsingRow::to_json).collect();
        json!({"total": self.total, "rows": rows, "next": self.next})
    }

    /// What [`Using::to_json`] wrote; `None` for anything else.
    pub fn read(v: &Value) -> Option<Using> {
        let rows = v["rows"].as_array()?.iter().map(UsingRow::read);
        Some(Using {
            total: v["total"].as_u64()? as usize,
            rows: rows.collect::<Option<_>>()?,
            next: v["next"].as_u64().map(|n| n as usize),
        })
    }
}

/// The order they are shown in, since the first ones alone are at first: those whose state is
/// not known, then those with errors, then the others, each by id.
pub fn in_order(rows: &mut [UsingRow]) {
    let place = |r: &UsingRow| match &r.said {
        Err(_) => 0,
        Ok(row) if row.parts.iter().any(|p| p.tone == Tone::Failed) => 1,
        Ok(_) => 2,
    };
    crate::sort::by(rows, |a, b| (place(a), &a.id).cmp(&(place(b), &b.id)));
}

#[cfg(test)]
mod tests;
