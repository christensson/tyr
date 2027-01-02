//! The text of `tyr create`.

use super::link::full_name;
use super::*;
use tyr_core::api::create::like::Like;

/// How many linking items are named.
const NAMED: usize = 10;

/// `items` by name, the first ones of many.
fn named(items: &[tyr_core::api::ItemSummary]) -> String {
    let mut names: Vec<String> = items.iter().take(NAMED).map(full_name).collect();
    if items.len() > NAMED {
        names.push(format!("and {} more", items.len() - NAMED));
    }
    names.join(", ")
}

/// What the item `new` took of the one it is like, what not and why, and who links to that one.
fn like_text(s: &Styles, like: &Like, new: &str) -> String {
    let old = like.item.name();
    let mut out = String::new();
    let fields = (like.fields.iter()).map(|(k, v)| format!("{k}={v}"));
    let links = like.links.iter().map(|l| {
        let review = if l.review { " (to review)" } else { "" };
        format!("{} → {}{review}", l.link_type, full_name(&l.to))
    });
    let taken: Vec<String> = fields.chain(links).collect();
    if !taken.is_empty() {
        out.push_str(&format!("  as {}: {}\n", s.id(&old), taken.join(", ")));
    }
    if !like.left_out.is_empty() {
        let left = (like.left_out.iter()).map(|l| format!("{} ({})", l.name, l.why.words()));
        let left: Vec<String> = left.collect();
        out.push_str(&format!("  not taken: {}\n", left.join(", ")));
    }
    for x in &like.excused {
        let line = format!("  {new} needs no {x}: is that so for {new} too?\n");
        out.push_str(&s.warn(&line));
    }
    let n = like.linked_from.len();
    if n > 0 {
        let (items, link) = match n {
            1 => ("1 item links".to_string(), "not"),
            n => (format!("{n} items link"), "none"),
        };
        out.push_str(&format!(
            "  {items} to {old}, {link} to {new}: {}\n",
            named(&like.linked_from)
        ));
    }
    if let Some(how) = &like.hint {
        out.push_str(&format!("    {}\n", s.cmd(how)));
    }
    if let Some(split) = &like.split {
        if let Some(title) = &split.title {
            out.push_str(&format!("  the title of {old} is now \"{title}\"\n"));
        }
        let mut then = Vec::new();
        if split.to_review > 0 {
            let links = match split.to_review {
                1 => "1 link to it needs a review".to_string(),
                n => format!("{n} links to it need a review"),
            };
            let to = tyr_core::api::option_word("--to", &old);
            then.push(tyr_core::hint!("{links}: `tyr review --list {}`", to));
        }
        if !split.read_again.is_empty() {
            then.push(format!("read again: {}", named(&split.read_again)));
        }
        let then = match then.is_empty() {
            true => String::new(),
            false => format!(": {}", then.join("; ")),
        };
        out.push_str(&format!(
            "  {old} no longer has this text{}\n",
            s.cmd(&then)
        ));
        if split.own_to_review > 0 {
            let links = match split.own_to_review {
                1 => "1 needs a review".to_string(),
                n => format!("{n} need a review"),
            };
            let word = tyr_core::api::command_word(&old);
            out.push_str(&s.cmd(&tyr_core::hint!("  {old}'s own links were judged with its old text, {links}: `tyr review {} --list`\n", word)));
            if let Some(how) = &split.own_hint {
                out.push_str(&format!("    {}\n", s.cmd(how)));
            }
        }
        for lacks in &split.lacks {
            out.push_str(&s.warn(&format!("  {lacks}\n")));
        }
        if !split.gone.is_empty() {
            let gone: Vec<String> = split.gone.iter().map(|g| format!("\"{g}\"")).collect();
            let line = format!("  in neither text now: {}\n", gone.join(", "));
            out.push_str(&s.warn(&line));
        }
        if let Some(lead) = &split.leads_nothing {
            let line = format!("  {old} still says \"{lead}\", and the list after it is gone\n");
            out.push_str(&s.warn(&line));
        }
        out.push_str(&still_text(s, split.still.as_ref(), false));
    }
    if !like.unavailable.is_empty() {
        let projects = tyr_core::users::in_unavailable(&like.unavailable);
        out.push_str(&format!("  links to {old} may also be {projects}\n"));
    }
    out
}

/// What a new item's text says of its number, where its key is another.
fn number_text(s: &Styles, r: &CreateResult) -> String {
    let Some(number) = &r.number else {
        return String::new();
    };
    let but = (r.key.as_ref()).map_or(String::new(), |k| format!(", but its key is {k}"));
    s.warn(&format!("  its text begins with {number}{but}\n"))
}

/// An item only looked at.
fn checked_text(s: &Styles, r: &CreateResult) -> String {
    let name = (r.key.as_deref()).map_or("an item without a key".to_string(), |k| s.id(k));
    let at = format!(
        "{}:{}",
        r.file.as_deref().unwrap_or_default(),
        r.line.unwrap_or(1)
    );
    let mut out = format!("would make {name} of the text at {}\n", s.dim(&at));
    out.push_str(&number_text(s, r));
    if !r.findings.is_empty() {
        out.push_str("  written, `tyr check` would then also say:\n");
        out.push_str(&findings_text(s, &r.findings));
    }
    out
}

impl Text for CreateResult {
    fn text(&self, s: &Styles) -> String {
        if self.checked {
            return checked_text(s, self) + "nothing written\n";
        }
        match (&self.text, &self.file) {
            (Some(t), _) => t.clone(),
            (None, Some(f)) => {
                let assigned: String = self
                    .assigned
                    .iter()
                    .map(|(k, v)| format!("  {k}={v}"))
                    .collect();
                let new =
                    (self.key.as_deref()).unwrap_or_else(|| tyr_core::scan::short_id(&self.id));
                let mut findings =
                    (self.like.as_deref()).map_or(String::new(), |l| like_text(s, l, new));
                if let Some(note) = &self.note {
                    findings.push_str(&format!("  {}\n", s.cmd(note)));
                }
                for u in &self.now_under {
                    findings.push_str(&format!("  {}\n", u.line(true)));
                }
                for link in &self.to_review {
                    findings.push_str(&format!("  {link}\n"));
                }
                findings.push_str(&number_text(s, self));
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
        let one = |c: &CreateResult| match c.checked {
            true => checked_text(s, c),
            false => c.text(s),
        };
        let mut out: String = self.created.iter().map(one).collect();
        if !self.left_out.is_empty() {
            out.push_str(&s.warn("left out, between these items and in none:\n"));
            for l in &self.left_out {
                out.push_str(&format!("  line {}  {}\n", l.line, l.text));
            }
            if self.left_out_more > 0 {
                out.push_str(&format!("  and {} more\n", self.left_out_more));
            }
        }
        if self.around > 0 {
            let texts = count_of(self.around, "text");
            out.push_str(&format!(
                "above the first and below the last: {texts} in no item\n"
            ));
        }
        if !self.findings.is_empty() {
            out.push_str("besides these items:\n");
            out.push_str(&findings_text(s, &self.findings));
        }
        if self.checked {
            out.push_str("nothing written\n");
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
