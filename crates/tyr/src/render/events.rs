use super::*;
use tyr_core::api::events::{EventsResult, Status, TypeSection, Verdict};

/// A verdict in its colour: pass green, fail red, the others in the warning colour.
fn verdict(s: &Styles, v: Verdict) -> String {
    match v {
        Verdict::Pass => s.ok(v.word()),
        Verdict::Fail => s.err(v.word()),
        _ => s.warn(v.word()),
    }
}

fn status(s: &Styles, v: Status) -> String {
    match v {
        Status::Pass => s.ok(v.word()),
        Status::Fail => s.err(v.word()),
        _ => s.warn(v.word()),
    }
}

/// `name=value` for each field but `skip`, values as they read.
fn fields_text(
    fields: &std::collections::BTreeMap<String, serde_json::Value>,
    skip: Option<&str>,
) -> String {
    (fields.iter())
        .filter(|(k, _)| Some(k.as_str()) != skip)
        .map(|(k, v)| format!("{k}={}", value_text(v)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The counts of a section in one line: its targets per outcome (or in all), then its
/// items per status through each link.
pub fn section_counts(t: &TypeSection) -> String {
    let mut parts = Vec::new();
    if t.counts.is_empty() {
        parts.push(format!("{}", count_of(t.targets.len(), "target")));
    } else {
        let per: Vec<String> = (t.counts.iter())
            .map(|(v, n)| format!("{n} {}", v.word()))
            .collect();
        parts.push(format!(
            "{}: {}",
            count_of(t.targets.len(), "target"),
            per.join(", ")
        ));
    }
    for x in &t.through {
        let per: Vec<String> = (Status::ALL.iter())
            .filter_map(|st| x.counts.get(st).map(|n| format!("{n} {}", st.word())))
            .collect();
        parts.push(format!(
            "{} through {}: {}",
            count_of(x.items.len(), "item"),
            x.link,
            if per.is_empty() {
                "none".to_string()
            } else {
                per.join(", ")
            }
        ));
    }
    parts.join("; ")
}

fn section_text(s: &Styles, t: &TypeSection, out: &mut String) {
    out.push_str(&format!(
        "{} ({}, {})\n",
        s.bold(&t.label),
        t.event_type,
        count_of(t.events, "event")
    ));
    if let Some(o) = &t.outcome {
        out.push_str(&format!(
            "  {}\n",
            s.dim(&format!(
                "outcome by {}: pass {}; fail {}; any other value not concluded",
                o.field,
                o.pass.join(", "),
                if o.fail.is_empty() {
                    "none".to_string()
                } else {
                    o.fail.join(", ")
                }
            ))
        ));
    }
    if !t.sources.is_empty() {
        out.push_str("  sources:\n");
        for (k, src) in t.sources.iter().enumerate() {
            out.push_str(&format!(
                "    [{}] {}  {}  {}\n",
                k + 1,
                src.source_type,
                fields_text(&src.fields, None),
                s.dim(&format!("{}:{}", src.file, src.line))
            ));
        }
    }
    if !t.targets.is_empty() {
        out.push_str("  targets:\n");
    }
    for row in &t.targets {
        let mark = row.outcome.map(|v| format!("{}  ", verdict(s, v)));
        out.push_str(&format!(
            "    {}{}\n",
            mark.unwrap_or_default(),
            row.item.one_line(s)
        ));
        let by = t.outcome.as_ref().map(|o| o.field.as_str());
        for e in &row.events {
            let src = e
                .source
                .map_or("[-]".to_string(), |k| format!("[{}]", k + 1));
            // The outcome first, with the value that gave it.
            let v = e.outcome.map(|v| {
                let value = by.and_then(|f| e.fields.get(f)).map(value_text);
                match value {
                    Some(x) => format!("{} ({x})  ", verdict(s, v)),
                    None => format!("{}  ", verdict(s, v)),
                }
            });
            let rest = fields_text(&e.fields, by);
            out.push_str(&format!(
                "      {src} {}{}{}{}\n",
                v.unwrap_or_default(),
                rest,
                if rest.is_empty() { "" } else { "  " },
                s.dim(&format!("{}:{}", e.file, e.line))
            ));
        }
    }
    for x in &t.through {
        out.push_str(&format!("  through {}:\n", x.link));
        for i in &x.items {
            let from: Vec<String> = (i.targets.iter())
                .map(|l| format!("{} {}", l.name, l.outcome.word()))
                .collect();
            let from = if from.is_empty() {
                String::new()
            } else {
                format!("  {}", s.dim(&format!("← {}", from.join(", "))))
            };
            out.push_str(&format!(
                "    {}  {}{from}\n",
                status(s, i.status),
                i.item.one_line(s)
            ));
        }
    }
    out.push_str(&format!("  {}\n", section_counts(t)));
}

impl Text for EventsResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for t in &self.types {
            section_text(s, t, &mut out);
        }
        if self.types.is_empty() {
            out.push_str(&format!(
                "{}\n",
                s.dim("No event of the types asked for in these files.")
            ));
        }
        for d in &self.diagnostics {
            let sev = match d.severity {
                Severity::Error => s.err(&format!("error[{}]", d.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", d.code)),
            };
            let item = (d.item.as_deref())
                .map(|k| format!("{k}: "))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}:{}:{}: {sev}: {item}{}\n",
                d.file,
                d.line,
                d.col,
                s.cmd(&d.message)
            ));
        }
        let status = if self.ok { s.ok("ok") } else { s.err("failed") };
        let events: usize = self.files.iter().map(|f| f.events).sum();
        let not_pass =
            self.strict && (self.types.is_empty() || self.types.iter().any(|t| !t.all_pass()));
        out.push_str(&format!(
            "{status}: {} in {}; {}, {}{}\n",
            count_of(events, "event"),
            count_of(self.files.len(), "file"),
            count_of(self.errors, "error"),
            count_of(self.warnings, "warning"),
            if not_pass { "; not all pass" } else { "" }
        ));
        out
    }
}
