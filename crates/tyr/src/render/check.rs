use super::*;

/// Up to how many projects that are not available each have a line of their own.
const MANY_MISSING: usize = 4;

impl Text for CheckResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for f in &self.fixed {
            if !f.ids.is_empty() {
                out.push_str(&format!(
                    "{}: assigned {} new id{}\n",
                    f.file,
                    f.ids.len(),
                    plural(f.ids.len())
                ));
            }
            match (f.restyled, f.restyled_doc) {
                (0, false) => {}
                (0, true) => out.push_str(&format!("{}: rewrote the document's tag\n", f.file)),
                (n, doc) => out.push_str(&format!(
                    "{}: rewrote the tags of {n} item{}{}\n",
                    f.file,
                    plural(n),
                    if doc { " and the document's tag" } else { "" }
                )),
            }
            if f.rewrapped > 0 {
                out.push_str(&format!(
                    "{}: wrapped {} long opening tag{}\n",
                    f.file,
                    f.rewrapped,
                    plural(f.rewrapped)
                ));
            }
            if f.targets > 0 {
                out.push_str(&format!(
                    "{}: wrote the target's id in {} link{} written by key\n",
                    f.file,
                    f.targets,
                    plural(f.targets)
                ));
            }
            if f.link_texts > 0 {
                out.push_str(&format!(
                    "{}: wrote the target's key as the text of {} link{}\n",
                    f.file,
                    f.link_texts,
                    plural(f.link_texts)
                ));
            }
            if f.plain_keys > 0 {
                out.push_str(&format!(
                    "{}: turned {} plain key{} into {}\n",
                    f.file,
                    f.plain_keys,
                    plural(f.plain_keys),
                    if f.plain_keys == 1 {
                        "a reference"
                    } else {
                        "references"
                    }
                ));
            }
            if f.upgraded > 0 {
                out.push_str(&format!(
                    "{}: wrote {} fingerprint{} of an older form in the current form: the link{} stay{} reviewed\n",
                    f.file,
                    f.upgraded,
                    plural(f.upgraded),
                    plural(f.upgraded),
                    if f.upgraded == 1 { "s" } else { "" }
                ));
            }
            if f.reviewed > 0 {
                out.push_str(&format!(
                    "{}: recorded {} reviewed link{} again: the text its target shows is unchanged\n",
                    f.file,
                    f.reviewed,
                    plural(f.reviewed)
                ));
            }
            if f.refs > 0 {
                out.push_str(&format!(
                    "{}: rewrote {} reference{}\n",
                    f.file,
                    f.refs,
                    plural(f.refs)
                ));
            }
            if f.queries > 0 {
                out.push_str(&format!(
                    "{}: rewrote the items of {}\n",
                    f.file,
                    if f.queries == 1 {
                        "1 query".to_string()
                    } else {
                        format!("{} queries", f.queries)
                    }
                ));
            }
            if f.tables > 0 {
                out.push_str(&format!(
                    "{}: rewrote the rows of {} table{}\n",
                    f.file,
                    f.tables,
                    plural(f.tables)
                ));
            }
            if f.derived > 0 {
                out.push_str(&format!(
                    "{}: removed {} value{} written under a derived field's name\n",
                    f.file,
                    f.derived,
                    plural(f.derived)
                ));
            }
            if f.paired > 0 {
                out.push_str(&format!(
                    "{}: paired {} self-closing tag{} in documentation comments\n",
                    f.file,
                    f.paired,
                    plural(f.paired)
                ));
            }
        }
        // A product may list dozens of projects, and few machines have them all: many that
        // are missing are one line, or they would bury the rest.
        let missing: Vec<&str> = (self.diagnostics.iter().flatten())
            .filter(|d| d.code == tyr_core::diagnostic::Code::ExternalUnavailable)
            .filter_map(|d| d.message.strip_prefix("project '")?.split('\'').next())
            .collect();
        let together = missing.len() > MANY_MISSING;
        let mut said = false;
        for d in self.diagnostics.iter().flatten() {
            let missing_too = together && d.code == tyr_core::diagnostic::Code::ExternalUnavailable;
            if missing_too && std::mem::replace(&mut said, true) {
                continue;
            }
            let several;
            let message = match missing_too {
                true => {
                    several = format!(
                        "{} projects are not available: {}; links into them were not checked \
                         (`tyr projects` says why each, `tyr info` how many links)",
                        missing.len(),
                        tyr_core::users::some_of(&missing, "and")
                    );
                    &several
                }
                false => &d.message,
            };
            let sev = match d.severity {
                Severity::Error => s.err(&format!("error[{}]", d.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", d.code)),
            };
            let item = d
                .item
                .as_deref()
                .map(|k| format!("{k}: "))
                .unwrap_or_default();
            out.push_str(&format!(
                "{}:{}:{}: {sev}: {item}{}\n",
                d.file,
                d.line,
                d.col,
                s.cmd(message)
            ));
        }
        for c in self.summary.iter().flatten() {
            let sev = match c.severity {
                Severity::Error => s.err(&format!("error[{}]", c.code)),
                Severity::Warning => s.warn(&format!("warning[{}]", c.code)),
            };
            let rule = c
                .rule
                .as_deref()
                .map(|r| format!(" {r}"))
                .unwrap_or_default();
            // "7 items, each needs …": the rule is a sentence about one item.
            let each = match (&c.rule, c.count) {
                (None, _) => "",
                (Some(_), 1) => " item",
                (Some(_), _) => " items, each",
            };
            out.push_str(&format!("{sev}: {}{each}{rule}\n", c.count));
            for d in &c.examples {
                let item = d
                    .item
                    .as_deref()
                    .map(|k| format!("{k}: "))
                    .unwrap_or_default();
                out.push_str(&format!(
                    "  {}:{}:{}: {item}{}\n",
                    d.file,
                    d.line,
                    d.col,
                    s.cmd(&d.message)
                ));
            }
            if c.count > c.examples.len() {
                // The keys the examples do not show already.
                let rest: Vec<&str> = c
                    .items
                    .iter()
                    .filter(|k| !c.examples.iter().any(|d| d.item.as_ref() == Some(*k)))
                    .map(String::as_str)
                    .collect();
                let more = format!("and {} more", c.count - c.examples.len());
                // Past the keys named: how many more items, and where all are.
                let left = match c.items_more {
                    0 => String::new(),
                    n => format!(
                        ", {}",
                        s.dim(&s.cmd(&format!("and {n} more item{} (`tyr check`)", plural(n))))
                    ),
                };
                if rest.is_empty() {
                    out.push_str(&format!("  {}\n", s.dim(&more)));
                } else {
                    out.push_str(&format!("  {}: {}{left}\n", s.dim(&more), rest.join(", ")));
                }
            }
        }
        if let Some(h) = &self.hint {
            out.push_str(&format!("{}\n", s.dim(&s.cmd(h))));
        }
        for n in &self.notes {
            out.push_str(&format!("{}\n", s.dim(&s.cmd(&format!("note: {n}")))));
        }
        let status = if self.ok { s.ok("ok") } else { s.err("failed") };
        let place = match &self.scope {
            Some(paths) => paths.join(", "),
            None => format!("{} file{}", self.files_scanned, plural(self.files_scanned)),
        };
        let refs = if self.refs > 0 {
            format!(", {} reference{}", self.refs, plural(self.refs))
        } else {
            String::new()
        };
        let obsolete = match self.obsolete {
            0 => String::new(),
            n => format!(" ({n} obsolete)"),
        };
        out.push_str(&format!(
            "{status}: {} item{}{obsolete}, {} link{}{refs} in {place}; {} error{}, {} warning{}{}\n",
            self.items,
            plural(self.items),
            self.links,
            plural(self.links),
            self.errors,
            plural(self.errors),
            self.warnings,
            plural(self.warnings),
            match self.warnings_hidden {
                0 => "",
                _ => " (not listed)",
            },
        ));
        out.push_str(&stamp::stamp_line(s, self.stamp.as_ref()));
        out
    }
}
