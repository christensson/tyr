use super::*;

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
