//! The text of `tyr info`.

use super::*;
use tyr_core::api::events::results::Tone;
use tyr_core::api::how_far::{Kind, Part};
use tyr_core::shell::Word;

/// The heading of a section of `info`, padded so that the values line up.
fn heading(s: &Styles, h: &str) -> String {
    format!(
        "{}{}",
        s.bold(h),
        " ".repeat(12usize.saturating_sub(h.chars().count()))
    )
}

/// Rows `  name  n`, the numbers right-aligned after the longest name.
fn count_rows(rows: &[(String, usize)], name: impl Fn(&str) -> String) -> String {
    let w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);
    rows.iter()
        .map(|(k, n)| {
            format!(
                "  {}{} {n:>5}\n",
                name(k),
                " ".repeat(w - k.chars().count())
            )
        })
        .collect()
}

/// A part of a line of how far the project is, in its tone.
fn in_tone(s: &Styles, p: &Part) -> String {
    match p.tone {
        Tone::Plain => p.text.clone(),
        Tone::Muted => s.dim(&p.text),
        Tone::Strong => s.bold(&p.text),
        Tone::Warn => s.warn(&p.text),
        Tone::Failed => s.err(&p.text),
    }
}

impl Text for InfoResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        let p = &self.project;
        let mut about = vec![tilde(&p.root), format!("model {}", p.model)];
        if let Some(v) = &p.vcs {
            about.push(format!("vcs {v}"));
        }
        if let Some(i) = &p.index {
            let i = std::path::Path::new(i);
            let name = i.file_name().unwrap_or_default().to_string_lossy();
            let dir = i
                .parent()
                .map(|d| d.display().to_string())
                .unwrap_or_default();
            about.push(format!("via {name} ({})", tilde(&dir)));
        }
        out.push_str(&format!(
            "{}{}  {}\n",
            heading(s, "Project"),
            s.id(p.id.as_deref().unwrap_or("(no id)")),
            s.dim(&about.join(", "))
        ));
        if let Some(sc) = &self.scope {
            out.push_str(&format!(
                "{}{} ({} of {} item{})\n",
                heading(s, "Scope"),
                sc.paths.join(", "),
                sc.items,
                sc.items_total,
                plural(sc.items_total)
            ));
        }
        let waits = (self.review.as_ref()).is_some_and(|r| r.suspect + r.unreviewed > 0);
        let mut paths = vec![Word::default()];
        for p in self.scope.iter().flat_map(|s| &s.paths) {
            paths.push(tyr_core::api::command_word(p));
        }
        let of_paths = |command: &str| tyr_core::hint!("(`tyr {command}{}`)", Word::all(&paths));
        for line in &self.how_far.lines {
            // The command that lists what the line counts.
            let command = match line.kind {
                Kind::NotRead => Some("(`tyr check`)".to_string()),
                Kind::Decided => None,
                Kind::Linked => Some(of_paths("coverage")),
                Kind::Tested => {
                    (self.tested.as_ref()).map(|t| tyr_core::hint!("(`{}`)", t.command))
                }
                Kind::ToReview => waits.then(|| of_paths("review")),
                Kind::ToRepair => Some(of_paths("check")),
            };
            for (k, row) in line.rows.iter().enumerate() {
                out.push_str(&match k {
                    0 => heading(s, line.kind.name()),
                    _ => " ".repeat(12),
                });
                let parts: Vec<String> = (row.parts.iter()).map(|p| in_tone(s, p)).collect();
                out.push_str(&parts.join(", "));
                if let Some(c) = command.as_ref().filter(|_| k == 0) {
                    out.push_str(&format!("  {}", s.dim(&s.cmd(c))));
                }
                out.push('\n');
            }
        }

        let d = &self.documents;
        let mut kinds = vec![format!("{} with items", d.with_items)];
        if d.without_items > 0 {
            kinds.push(format!(
                "{} with only references, lists or tables",
                d.without_items
            ));
        }
        out.push_str(&format!(
            "{}{} in {} files scanned: {}\n",
            heading(s, "Documents"),
            d.total,
            self.files_scanned,
            kinds.join(", ")
        ));
        let rows: Vec<(String, usize)> = d
            .by_file_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| k.to_string()));

        out.push_str(&format!("{}{}\n", heading(s, "Items"), self.items));
        if self.obsolete > 0 {
            out.push_str(&format!(
                "  {}\n",
                s.dim(&format!(
                    "and {} obsolete, not counted (see them with tyr list -q obsolete)",
                    self.obsolete
                ))
            ));
        }
        let rows: Vec<(String, usize)> = self
            .items_by_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| s.ty(k)));
        out.push_str(&format!("{}{}\n", heading(s, "Links"), self.links));
        let rows: Vec<(String, usize)> = self
            .links_by_type
            .iter()
            .map(|(k, n)| (k.clone(), *n))
            .collect();
        out.push_str(&count_rows(&rows, |k| s.link(k)));

        if let Some(r) = &self.refs {
            let mut problems = Vec::new();
            if r.stale > 0 {
                problems.push(s.warn(&format!("{} stale", r.stale)));
            }
            if r.dangling > 0 {
                problems.push(s.err(&format!("{} dangling", r.dangling)));
            }
            let queries = |n: usize| if n == 1 { "query" } else { "queries" };
            if r.stale_queries > 0 {
                problems.push(s.warn(&format!(
                    "{} stale {}",
                    r.stale_queries,
                    queries(r.stale_queries)
                )));
            }
            if r.stale_tables > 0 {
                problems.push(s.warn(&format!(
                    "{} stale table{}",
                    r.stale_tables,
                    plural(r.stale_tables)
                )));
            }
            if r.invalid_queries > 0 {
                problems.push(s.err(&format!(
                    "{} invalid {}",
                    r.invalid_queries,
                    queries(r.invalid_queries)
                )));
            }
            let problems = if problems.is_empty() {
                String::new()
            } else {
                format!(" ({})", problems.join(", "))
            };
            out.push_str(&format!(
                "{}{}{problems}, to {}\n",
                heading(s, "References"),
                r.total,
                count_of(r.items_referred_to, "item")
            ));
            let rows: Vec<(String, usize)> = [
                ("in items", r.in_items),
                ("outside items", r.outside_items),
                ("lists", r.lists),
                ("tables", r.tables),
                ("queries", r.queries),
            ]
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .map(|(k, n)| (k.to_string(), n))
            .collect();
            out.push_str(&count_rows(&rows, |k| k.to_string()));
        }

        if !self.externals.is_empty() {
            out.push_str(&format!(
                "{}{}  {}\n",
                heading(s, "Externals"),
                self.externals.len(),
                s.dim(&s.cmd("(`tyr projects`)"))
            ));
            let w = self
                .externals
                .iter()
                .map(|e| e.id.chars().count())
                .max()
                .unwrap_or(0);
            for e in &self.externals {
                let held = match e.items {
                    Some(n) => count_of(n, "item"),
                    None => s.warn("not available"),
                };
                out.push_str(&format!(
                    "  {}{}  {held}; from here {}, {}{}\n",
                    s.id(&e.id),
                    " ".repeat(w - e.id.chars().count()),
                    count_of(e.links, "link"),
                    count_of(e.refs, "reference"),
                    if e.readonly {
                        s.dim(" (read-only from here)")
                    } else {
                        String::new()
                    },
                ));
            }
        }

        if !self.coverage.is_empty() {
            out.push_str(&format!(
                "{}{}\n",
                heading(s, "Coverage"),
                s.dim(&s.cmd("(`tyr coverage` lists the items without the link)"))
            ));
            out.push_str(&coverage_lines(
                s,
                &self.coverage,
                false,
                self.scope.is_some(),
            ));
        }
        let t = &self.timing;
        out.push_str(&format!(
            "{}{} ms: model {} ms, scan {} ms ({} files, {}{}), index {} ms\n",
            heading(s, "Load time"),
            ms(t.total_ms),
            ms(t.model_ms),
            ms(t.scan_ms),
            self.files_scanned,
            bytes(t.bytes_scanned),
            t.derive_ms
                .map(|d| format!(", derived values {} ms", ms(d)))
                .unwrap_or_default(),
            ms(t.index_ms)
        ));
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}

/// Milliseconds with a precision that suits their size.
fn ms(v: f64) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// A byte count in B, kB or MB.
fn bytes(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{:.1} kB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}
