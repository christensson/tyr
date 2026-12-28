use super::*;

impl Text for CreateResult {
    fn text(&self, s: &Styles) -> String {
        match (&self.text, &self.file) {
            (Some(t), _) => t.clone(),
            (None, Some(f)) => {
                let assigned: String = self
                    .assigned
                    .iter()
                    .map(|(k, v)| format!("  {k}={v}"))
                    .collect();
                let mut findings = String::new();
                if let Some(note) = &self.note {
                    findings.push_str(&format!("  {}\n", s.cmd(note)));
                }
                findings.push_str(&findings_text(s, &self.findings));
                if let Some(how) = &self.no_key {
                    findings.push_str(&format!("  {}\n", s.cmd(how)));
                }
                // In a document: where it stands, in the words every front end uses.
                if let Some(place) = &self.place {
                    let assigned: String = (self.assigned.iter())
                        .filter(|(_, v)| self.key.as_ref() != Some(v))
                        .map(|(k, v)| format!("  {k}={v}"))
                        .collect();
                    return format!(
                        "created {} {}, {}{assigned}\n{}{findings}",
                        s.id(self.key.as_deref().unwrap_or(&self.id)),
                        place.text,
                        s.dim(&format!("{f}:{}", self.line.unwrap_or(1))),
                        place_note(place)
                    );
                }
                let key = self
                    .key
                    .as_deref()
                    .filter(|k| !self.assigned.values().any(|v| v == k))
                    .map(|k| format!("  {k}"))
                    .unwrap_or_default();
                let above = self
                    .code_below
                    .as_deref()
                    .map(|c| format!(", above `{c}`"))
                    .unwrap_or_default();
                format!(
                    "{}{key}  {}{above}{assigned}\n{findings}",
                    s.id(&self.id),
                    s.dim(&format!("{f}:{}", self.line.unwrap_or(1)))
                )
            }
            (None, None) => format!("{}\n", self.id),
        }
    }
}

impl Text for CreateManyResult {
    fn text(&self, s: &Styles) -> String {
        let mut out: String = self.created.iter().map(|c| c.text(s)).collect();
        if !self.findings.is_empty() {
            out.push_str("besides these items:\n");
            out.push_str(&findings_text(s, &self.findings));
        }
        out
    }
}

impl Text for CreateOutput {
    fn text(&self, s: &Styles) -> String {
        match self {
            CreateOutput::One(r) => r.text(s),
            CreateOutput::Many(r) => r.text(s),
        }
    }
}
