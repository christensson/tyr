//! The text of `tyr list`.

use super::*;

impl Text for ListResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = listed(self, s);
        for e in &self.elsewhere {
            let note = tyr_core::hint!("note: none here; {}: `{}`", e.said(), e.command());
            out.push_str(&format!("{}\n", s.warn(&note)));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.warn(&format!("note: {n}"))));
        }
        out
    }
}

/// The items, rows, groups or count of a list.
fn listed(list: &ListResult, s: &Styles) -> String {
    if let Some(groups) = &list.groups {
        let mut out = String::new();
        for g in groups {
            let values: Vec<String> = g
                .values
                .iter()
                .map(|(k, v)| {
                    let v = if v.is_null() {
                        "-".to_string()
                    } else {
                        value_text(v)
                    };
                    format!("{k}={v}")
                })
                .collect();
            out.push_str(&format!("{:>5}  {}\n", g.count, values.join("  ")));
        }
        out.push_str(&format!("{:>5}  in all\n", list.count.unwrap_or(0)));
        if list.groups_overlap {
            out.push_str(&s.dim("items with several values count once in each value's group\n"));
        }
        return out;
    }
    if let Some(rows) = &list.rows {
        let mut out = String::new();
        for r in rows {
            let cells: Vec<String> = r
                .iter()
                .map(|v| {
                    if v.is_null() {
                        "-".to_string()
                    } else {
                        value_text(v)
                    }
                })
                .collect();
            out.push_str(&cells.join("\t"));
            out.push('\n');
        }
        if let Some(n) = list.count.filter(|&n| n > rows.len()) {
            out.push_str(&s.dim(&format!("{} of {n} item{}\n", rows.len(), plural(n))));
        }
        return out;
    }
    if list.items.is_empty()
        && let Some(n) = list.count
    {
        return format!("{n} item{}\n", plural(n));
    }
    if list.items.is_empty()
        && let Some(paths) = &list.scope
    {
        return format!("No items in {}\n", paths.join(", "));
    }
    // `full` leaves the short id out of the JSON; the table shows it all the same. A
    // document's key is its path, which is also its location: shown once.
    let is_doc = |r: &tyr_core::api::ItemSummary| r.item_type == tyr_core::model::DOC_TYPE;
    let rows: Vec<tyr_core::api::ItemSummary> = list
        .items
        .iter()
        .map(|i| {
            let mut s = i.summary.clone();
            if s.short_id.is_empty() && !is_doc(&s) {
                s.short_id = s.id.chars().take(8).collect();
            }
            s
        })
        .collect();
    let width = |t: &str| t.chars().count();
    let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(width(t)));
    let kw = rows
        .iter()
        .map(|r| r.key.as_deref().map_or(0, width))
        .max()
        .unwrap_or(0);
    let tw = rows.iter().map(|r| width(&r.item_type)).max().unwrap_or(0);
    let iw = rows.iter().map(|r| width(&r.short_id)).max().unwrap_or(0);
    let loc_of = |r: &tyr_core::api::ItemSummary| {
        if is_doc(r) {
            String::new()
        } else {
            format!("{}:{}", r.file, r.line)
        }
    };
    let lw = rows.iter().map(|r| width(&loc_of(r))).max().unwrap_or(0);
    let found_in = |item: &tyr_core::api::list::ListItem| match item.found_in.as_slice() {
        [] => String::new(),
        names => format!("  in {}", names.join(", ")),
    };
    let fw = (list.items.iter())
        .map(|i| width(&found_in(i)))
        .max()
        .unwrap_or(0);
    // Columns: id, key, type, title, location, fields. Only the title is cut to fit a terminal.
    let fixed =
        if iw > 0 { iw + 2 } else { 0 } + if kw > 0 { kw + 2 } else { 0 } + tw + 2 + 2 + lw + fw;
    let title_w = terminal_width().map(|w| w.saturating_sub(fixed).max(20));
    let mut out = String::new();
    for (r, item) in rows.into_iter().zip(&list.items) {
        let loc = loc_of(&r);
        let id = if iw > 0 {
            format!("{}{}  ", s.id(&r.short_id), pad(&r.short_id, iw))
        } else {
            String::new()
        };
        let key = if kw > 0 {
            let k = r.key.as_deref().unwrap_or("");
            format!("{}{}  ", s.key(k), pad(k, kw))
        } else {
            String::new()
        };
        let full = if r.obsolete {
            format!("(obsolete) {}", r.title)
        } else {
            r.title.clone()
        };
        let title = match title_w {
            Some(w) => {
                let t = truncate(&full, w);
                format!("{t}{}", pad(&t, w))
            }
            None => full,
        };
        let loc = if loc.is_empty() {
            String::new()
        } else {
            format!("  {}", s.dim(&loc))
        };
        // Words found in fields alone: which.
        let found_in = match found_in(item) {
            none if none.is_empty() => none,
            said => s.dim(&said),
        };
        let line = format!(
            "{id}{key}{}{}  {title}{loc}{found_in}",
            s.ty(&r.item_type),
            pad(&r.item_type, tw),
        );
        out.push_str(line.trim_end());
        out.push('\n');
    }
    if let Some(n) = list.count {
        out.push_str(&s.dim(&format!("{} of {n} item{}\n", list.items.len(), plural(n))));
    }
    out
}
