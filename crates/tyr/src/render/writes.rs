use super::*;

impl Text for DeleteResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for d in &self.deleted {
            out.push_str(&format!("deleted: {}\n", d.one_line(s)));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for tyr_core::api::moving::MoveResult {
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        for m in &self.moved {
            out.push_str(&format!(
                "moved: {}  ({}:{})\n",
                m.one_line(s),
                m.file,
                m.line
            ));
        }
        for f in &self.files_removed {
            out.push_str(&format!("removed {f}, which held nothing else\n"));
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}

impl Text for tyr_core::api::edit_model::EditModelResult {
    fn text(&self, s: &Styles) -> String {
        let what = if self.written {
            "changed"
        } else if self.changed {
            "valid, not written"
        } else {
            "unchanged, valid"
        };
        let mut msg = format!(
            "{what}: {} ({} item types, {} link rules)\n",
            self.path, self.item_types, self.link_rules
        );
        for x in &self.externals {
            msg.push_str(&format!("{}\n", s.cmd(x)));
        }
        if let Some(h) = &self.hint {
            msg.push_str(&format!("{}\n", s.cmd(h)));
        }
        msg
    }
}

impl Text for ObsoleteResult {
    fn text(&self, s: &Styles) -> String {
        let what = match (self.obsolete, self.changed) {
            (true, true) => "obsolete",
            (true, false) => "already obsolete",
            (false, true) => "active again",
            (false, false) => "not obsolete",
        };
        let mut out = format!("{what}: {}\n", self.item.one_line(s));
        if !self.linked_from.is_empty() {
            out.push_str(&format!(
                "{}\n",
                s.warn("still linked from (retarget or remove these links):")
            ));
            for l in &self.linked_from {
                out.push_str(&format!("  {}\n", l.one_line(s)));
            }
        }
        out.push_str(&findings_text(s, &self.findings));
        out
    }
}
