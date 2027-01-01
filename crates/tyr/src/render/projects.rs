//! The text of `tyr projects`.

use super::*;

impl Text for ProjectsResult {
    fn text(&self, s: &Styles) -> String {
        // Columns: id, where it is (or that it is missing), how that is known, what is there
        // and at which version.
        let rows: Vec<[String; 4]> = self
            .projects
            .iter()
            .map(|p| {
                let id = p.id.clone().unwrap_or_else(|| "(no id)".into());
                let place = match &p.path {
                    Some(path) => tilde(path),
                    None => "not found".into(),
                };
                let source = match p.role {
                    Role::This => "this project".to_string(),
                    _ => p.source.as_deref().map(tilde).unwrap_or_default(),
                };
                let what = match (&p.problem, p.items, &p.id) {
                    (Some(why), _, id) => {
                        let what = match id {
                            Some(id) if why == tyr_core::api::NOT_FOUND => {
                                format!("record it with: tyr projects add {id} PATH")
                            }
                            _ => why.clone(),
                        };
                        let what = match &p.url {
                            Some(u) => format!("get it from {u}; {what}"),
                            None => what,
                        };
                        match &p.takes {
                            Some(t) => format!("needed for {t}; {what}"),
                            None => what,
                        }
                    }
                    (None, Some(n), _) => format!("{n} item{}", if n == 1 { "" } else { "s" }),
                    (None, None, _) => String::new(),
                };
                [id, place, source, what]
            })
            .collect();
        let width = |c: usize| rows.iter().map(|r| r[c].chars().count()).max().unwrap_or(0);
        let (w0, w1, w2) = (width(0), width(1), width(2));
        let mut out = String::new();
        let here = (self.projects.first()).and_then(|p| p.path.as_deref());
        let here = here.unwrap_or(".");
        for (p, r) in self.projects.iter().zip(&rows) {
            let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(t.chars().count()));
            let place = if p.available {
                r[1].clone()
            } else {
                s.err(&r[1])
            };
            let what = if p.available {
                s.dim(&r[3])
            } else {
                s.warn(&r[3])
            };
            let version = (p.version()).map_or(String::new(), |v| s.dim(&format!("  {v}")));
            let wants = (p.wanted()).map_or(String::new(), |w| format!("  {w}"));
            let version = format!("{version}{}", s.dim(&wants));
            let mut note = match p.role {
                Role::Indirect => s.dim("  (through another external)"),
                Role::Registered => s.dim("  (not used here)"),
                _ => String::new(),
            };
            if p.readonly {
                note.push_str(&s.dim("  (read-only from here)"));
            }
            let line = format!(
                "{}{}  {place}{}  {}{}  {what}{version}{note}",
                s.id(&r[0]),
                pad(&r[0], w0),
                pad(&r[1], w1),
                s.dim(&r[2]),
                pad(&r[2], w2),
            );
            out.push_str(line.trim_end());
            out.push('\n');
            if let Some(n) = p.not_used_words(here) {
                out.push_str(&format!("  {}\n", s.warn(&n)));
            }
        }
        if self.projects.len() == 1 && self.projects[0].id.is_none() {
            out.push_str(
                &s.dim("Add `id: …` to the model so that other projects can refer to this one.\n"),
            );
        }
        out
    }
}
