//! The text of `tyr pins`, `tyr pin` and `tyr unpin`.

use super::*;

impl Text for tyr_core::api::pins::PinsResult {
    /// One row per pin, numbered as `tyr pin --at` counts: name, type, title, place; a
    /// pin no longer in the project says so with the command that unpins it. Then the
    /// count, whose list it is when another project's, and the note when there is one.
    fn text(&self, s: &Styles) -> String {
        let mut out = String::new();
        if let Some(n) = &self.note {
            out.push_str(&format!("{}\n", s.warn(n)));
        }
        if self.pins.is_empty() {
            out.push_str("no pinned items: `tyr pin ITEM` pins one\n");
            return out;
        }
        let width = |t: &str| t.chars().count();
        let pad = |t: &str, w: usize| " ".repeat(w.saturating_sub(width(t)));
        let names: Vec<String> = self.pins.iter().map(|p| p.name()).collect();
        let nw = names.iter().map(|n| width(n)).max().unwrap_or(0);
        let tw = (self.pins.iter())
            .map(|p| width(&p.item.item_type))
            .max()
            .unwrap_or(0);
        let iw = self.pins.len().to_string().len();
        let title_w = terminal_width().map(|w| w.saturating_sub(iw + nw + tw + 8).max(20));
        for (k, (p, name)) in self.pins.iter().zip(&names).enumerate() {
            let n = format!("{:>iw$}", k + 1);
            let lead = format!("{}  {}{}  ", s.dim(&n), s.key(name), pad(name, nw));
            let line = if p.gone || p.unavailable {
                // Another pin of the same name (the item pinned again under a new id):
                // the hint names this one by its id.
                let twin = names.iter().filter(|n| *n == name).count() > 1;
                let by = match twin && !p.doc {
                    true => &p.item.short_id,
                    false => name,
                };
                let why = match p.gone {
                    true => tyr_core::hint!(
                        "no longer in the project: `tyr unpin {}`",
                        tyr_core::api::name_word(by)
                    ),
                    false => "its project is not available (see `tyr projects`)".to_string(),
                };
                format!("{lead}{}  {}  {}", pad("", tw), p.item.title, s.warn(&why))
            } else {
                let full = match p.item.obsolete {
                    true => format!("(obsolete) {}", p.item.title),
                    false => p.item.title.clone(),
                };
                let title = match title_w {
                    Some(w) => truncate(&full, w),
                    None => full,
                };
                let place = match p.doc {
                    true => String::new(),
                    false => format!("  {}", s.dim(&format!("{}:{}", p.item.file, p.item.line))),
                };
                let ty = &p.item.item_type;
                format!("{lead}{}{}  {title}{place}", s.ty(ty), pad(ty, tw))
            };
            out.push_str(line.trim_end());
            out.push('\n');
        }
        let n = self.pins.len();
        // Seen from an external project: whose list it is.
        let whose = match &self.opened {
            Some(o) => format!("{o}'s list, "),
            None => String::new(),
        };
        out.push_str(&s.dim(&format!("{n} pinned (yours, {whose}not in the project)\n")));
        out
    }
}

/// `tyr pin` and `tyr unpin`: what changed, then the list as it is now.
pub fn pin_text(r: &tyr_core::api::pins::PinResult, s: &Styles, unpinning: bool) -> String {
    let mut out = String::new();
    if !r.pinned.is_empty() {
        out.push_str(&format!("pinned: {}\n", r.pinned.join(", ")));
    }
    if !r.unpinned.is_empty() {
        out.push_str(&format!("unpinned: {}\n", r.unpinned.join(", ")));
    }
    if !r.unchanged.is_empty() {
        let what = match unpinning {
            true => "not pinned",
            false => "already pinned",
        };
        out.push_str(&format!("{what}: {}\n", r.unchanged.join(", ")));
    }
    out.push_str(&r.list.text(s));
    out
}
