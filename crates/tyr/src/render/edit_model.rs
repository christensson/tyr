//! The text of a change of the model (`tyr model --replace` and the like).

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
        // `1 line added, 4 removed`.
        let mut lines = Vec::new();
        if self.lines_added > 0 {
            let n = self.lines_added;
            lines.push(format!("{n} line{} added", plural(n)));
        }
        if self.lines_removed > 0 {
            let n = self.lines_removed;
            lines.push(match lines.is_empty() {
                true => format!("{n} line{} removed", plural(n)),
                false => format!("{n} removed"),
            });
        }
        let mut msg = format!(
            "{what}: {}{}{} ({} item type{}, {} link rule{})\n",
            self.path,
            if lines.is_empty() { "" } else { ", " },
            lines.join(", "),
            self.item_types,
            plural(self.item_types),
            self.link_rules,
            plural(self.link_rules)
        );
        if let Some(note) = &self.note {
            msg.push_str(&format!("{note}\n"));
        }
        for x in &self.externals {
            msg.push_str(&format!("{}\n", s.cmd(x)));
        }
        if let Some(h) = &self.hint {
            msg.push_str(&format!("{}\n", s.cmd(h)));
        }
        msg
    }
}
