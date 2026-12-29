//! The text of `tyr show`, as written or rendered.

use super::*;
use std::collections::BTreeMap;

impl Text for ShowResult {
    fn text(&self, s: &Styles) -> String {
        self.text_as(s, TextMode::Plain)
    }
}

/// Plain text with the autolinks found in it clickable and in the link style.
fn linked_text(text: &str, found: &[tyr_core::autolink::Found], s: &Styles) -> String {
    let mut out = String::new();
    let mut last = 0;
    for f in found {
        if f.range.start < last {
            continue;
        }
        out.push_str(&text[last..f.range.start]);
        out.push_str(&hyperlink(s, &f.url, &s.paint(link_style(), &f.text)));
        last = f.range.end;
    }
    out.push_str(&text[last..]);
    out
}

/// The item's text rendered as the TUI shows it, as lines with terminal styles and
/// clickable links.
#[cfg(feature = "tui")]
pub fn rendered_markdown(text: &str, width: usize, s: &Styles) -> Vec<String> {
    use crate::tui::markdown::{is_link, render_links};
    let (lines, links) = render_links(text, width);
    // Link spans come in the order of `links`; a link wrapped over lines has several.
    let mut at = 0;
    let mut seen = String::new();
    let squash = |t: &str| t.chars().filter(|c| !c.is_whitespace()).collect::<String>();
    lines
        .iter()
        .map(|line| {
            let mut out = String::new();
            for span in &line.spans {
                let styled = s.paint(ansi_style(span.style), &span.content);
                if is_link(span.style)
                    && let Some((label, url)) = links.get(at)
                {
                    // A reference's `tyr:` address means nothing to a terminal.
                    if url.starts_with("tyr:") {
                        out.push_str(&styled);
                    } else {
                        out.push_str(&hyperlink(s, url, &styled));
                    }
                    seen.push_str(&squash(&span.content));
                    if seen.len() >= squash(label).len() {
                        at += 1;
                        seen.clear();
                    }
                } else {
                    out.push_str(&styled);
                }
            }
            out
        })
        .collect()
}

/// A ratatui style as a terminal style.
#[cfg(feature = "tui")]
fn ansi_style(st: ratatui::style::Style) -> Style {
    use anstyle::{Ansi256Color, Color as A, RgbColor};
    use ratatui::style::{Color as C, Modifier as M};
    let color = |c: C| -> Option<A> {
        Some(match c {
            C::Reset => return None,
            C::Black => AnsiColor::Black.into(),
            C::Red => AnsiColor::Red.into(),
            C::Green => AnsiColor::Green.into(),
            C::Yellow => AnsiColor::Yellow.into(),
            C::Blue => AnsiColor::Blue.into(),
            C::Magenta => AnsiColor::Magenta.into(),
            C::Cyan => AnsiColor::Cyan.into(),
            C::Gray => AnsiColor::White.into(),
            C::DarkGray => AnsiColor::BrightBlack.into(),
            C::LightRed => AnsiColor::BrightRed.into(),
            C::LightGreen => AnsiColor::BrightGreen.into(),
            C::LightYellow => AnsiColor::BrightYellow.into(),
            C::LightBlue => AnsiColor::BrightBlue.into(),
            C::LightMagenta => AnsiColor::BrightMagenta.into(),
            C::LightCyan => AnsiColor::BrightCyan.into(),
            C::White => AnsiColor::BrightWhite.into(),
            C::Indexed(n) => Ansi256Color(n).into(),
            C::Rgb(r, g, b) => RgbColor(r, g, b).into(),
        })
    };
    let mut out = Style::new();
    if let Some(c) = st.fg.and_then(color) {
        out = out.fg_color(Some(c));
    }
    if let Some(c) = st.bg.and_then(color) {
        out = out.bg_color(Some(c));
    }
    let m = st.add_modifier;
    if m.contains(M::BOLD) {
        out = out.bold();
    }
    if m.contains(M::DIM) {
        out = out.dimmed();
    }
    if m.contains(M::ITALIC) {
        out = out.italic();
    }
    if m.contains(M::UNDERLINED) {
        out = out.underline();
    }
    if m.contains(M::CROSSED_OUT) {
        out = out.strikethrough();
    }
    if m.contains(M::REVERSED) {
        out = out.invert();
    }
    out
}

impl ShowText for ShowResult {
    fn text_as(&self, s: &Styles, mode: TextMode) -> String {
        let rendered = matches!(mode, TextMode::Rendered { .. });
        let m = &self.summary;
        let mut out = String::new();
        if let Some(k) = &m.key {
            out.push_str(&format!("{}  ", s.key(k)));
        }
        out.push_str(&format!(
            "{}  {}{}\n",
            s.id(&m.id),
            s.ty(&m.item_type),
            if m.obsolete {
                format!("  {}", s.warn("(obsolete)"))
            } else {
                String::new()
            }
        ));
        let above = (self.code_below.as_ref()).map_or_else(String::new, |c| format!(", above {c}"));
        let place = format!("{}:{}{above}", m.file, m.line);
        out.push_str(&format!("{}\n", s.dim(&place)));
        // The document's own fields, when it has any: they hold for the item too.
        // Rendered, names and fixed values read as the model shows them (ADR 0037).
        let shown = |k: &str, v: &serde_json::Value, values: &BTreeMap<String, String>| match values
            .get(k)
            .filter(|_| rendered)
        {
            Some(t) => t.clone(),
            None => value_text(v),
        };
        if let Some(d) = self.doc.as_ref().filter(|d| !d.fields.is_empty()) {
            let fields: Vec<String> = (d.fields.iter())
                .map(|(k, v)| match rendered {
                    true => format!(
                        "{}: {}",
                        self.shown.doc_name(k),
                        shown(k, v, &self.shown.doc_values)
                    ),
                    false => format!("{k}={}", value_text(v)),
                })
                .collect();
            out.push_str(&format!(
                "{}\n",
                s.dim(&format!("document: {}  {}", d.title, fields.join("  ")))
            ));
        }
        if let Some(p) = &m.project {
            out.push_str(&format!(
                "{}\n",
                s.dim(&format!("in project {p} (read-only here)"))
            ));
        }
        if !self.fields.is_empty() {
            // A derived value reads `name =`: computed, not written (ADR 0026).
            let label = |k: &str| {
                let name = if rendered { self.shown.name(k) } else { k };
                if self.derived.iter().any(|d| d == k) {
                    format!("{name} =")
                } else {
                    format!("{name}:")
                }
            };
            let w = (self.fields.keys())
                .map(|k| label(k).chars().count())
                .max()
                .unwrap_or(0);
            for (k, v) in &self.fields {
                let l = label(k);
                // Rendered, a Markdown value is drawn as the text is, autolinks clickable
                // (ADR 0031).
                #[cfg(feature = "tui")]
                if let (TextMode::Rendered { width }, Some(md)) = (mode, self.display_fields.get(k))
                {
                    out.push_str(&format!("  {l}\n"));
                    for line in rendered_markdown(md, width.saturating_sub(6).max(20), s) {
                        out.push_str(format!("      {line}").trim_end());
                        out.push('\n');
                    }
                    continue;
                }
                // Rendered, a link shows its title, clickable, as in the TUI; a plain text
                // value its autolinks.
                let value = match (tyr_core::model::WebLink::from_json(v), v.as_str()) {
                    (Some(l), _) if rendered => {
                        hyperlink(s, &l.url, &s.paint(link_style(), &l.title))
                    }
                    (_, Some(text)) if rendered && self.field_links.contains_key(k) => {
                        linked_text(text, &self.field_links[k], s)
                    }
                    _ => shown(k, v, &self.shown.values),
                };
                if value.contains('\n') {
                    // A value of several lines: a block under its name (ADR 0027).
                    out.push_str(&format!("  {l}\n"));
                    for line in value.lines() {
                        out.push_str(&format!("      {line}\n").replace("      \n", "\n"));
                    }
                    continue;
                }
                out.push_str(&format!(
                    "  {l}{} {value}\n",
                    " ".repeat(w - l.chars().count())
                ));
            }
        }
        // As the TUI's text pane says in its title.
        if rendered {
            out.push_str(&format!(
                "{}\n",
                s.dim("rendered markdown (--plain shows the text as written)")
            ));
        }
        out.push('\n');
        match mode {
            TextMode::Plain => {
                for l in self.data.lines() {
                    out.push_str(&format!("    {l}\n"));
                }
            }
            TextMode::Rendered { width } => {
                #[cfg(feature = "tui")]
                for l in rendered_markdown(&self.display, width.saturating_sub(4).max(20), s) {
                    out.push_str(format!("    {l}").trim_end());
                    out.push('\n');
                }
                // No renderer: the text as written.
                #[cfg(not(feature = "tui"))]
                {
                    let _ = width;
                    for l in self.data.lines() {
                        out.push_str(&format!("    {l}\n"));
                    }
                }
            }
        }
        // By direction, as `trace` and the TUI: the arrow says which item the link is
        // written in. Unlike `trace`, each linked item's location is shown, since this is
        // the item's full record and the location is what one opens next.
        let section = |out: &mut String, title: &str, links: &[LinkView]| {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("{title} ({})", links.len()))
            ));
            if links.is_empty() {
                out.push_str(&format!("  {}\n", s.dim("(none)")));
            }
            for l in links {
                let arrow = arrow(l.outgoing);
                match &l.item {
                    Some(it) => out.push_str(&format!(
                        "  {} {arrow} {}{}  {}\n",
                        s.link(&l.link_type),
                        it.one_line(s),
                        review_suffix(s, l.review.as_deref()),
                        s.dim(&format!("{}:{}", it.file, it.line))
                    )),
                    None => out.push_str(&format!(
                        "  {} {arrow} {}\n",
                        s.link(&l.link_type),
                        broken(&l.target, l.project.as_deref(), s)
                    )),
                }
            }
        };
        section(&mut out, "Upstream", &self.upstream);
        section(&mut out, "Downstream", &self.downstream);
        // References only when there are any: they are not links, and most items have none.
        let refs = |out: &mut String, title: &str, list: &[RefView], outgoing: bool| {
            if list.is_empty() {
                return;
            }
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("{title} ({})", list.len()))
            ));
            for r in list {
                let state = match r.state.as_deref() {
                    Some("stale") => format!(" {}", s.warn("(stale)")),
                    // A reference to no item says so as a broken link does.
                    Some(_) if outgoing && r.item.is_none() => String::new(),
                    Some(other) => format!(" {}", s.err(&format!("({other})"))),
                    None => String::new(),
                };
                let what = match &r.item {
                    Some(it) if outgoing => format!(
                        "{}  {}",
                        it.one_line(s),
                        s.dim(&format!("{}:{}", it.file, it.line))
                    ),
                    Some(it) => format!(
                        "{}  {}",
                        it.one_line(s),
                        s.dim(&format!("{}:{}", r.file, r.line))
                    ),
                    None if outgoing => broken(&r.target, r.project.as_deref(), s),
                    None => format!("{}:{}", r.file, r.line),
                };
                out.push_str(&format!(
                    "  {} {} {what}{state}\n",
                    s.link("ref"),
                    arrow(outgoing)
                ));
            }
        };
        refs(&mut out, "References", &self.refs, true);
        refs(&mut out, "Referenced by", &self.referenced_by, false);
        if !self.listed_by.is_empty() {
            out.push_str(&format!(
                "\n{}\n",
                s.bold(&format!("Listed by ({})", self.listed_by.len()))
            ));
            for q in &self.listed_by {
                let at = s.dim(&format!("{}:{}", q.file, q.line));
                let what = match &q.item {
                    Some(it) => format!("{}  {at}", it.one_line(s)),
                    None => at,
                };
                out.push_str(&format!(
                    "  {} {} {what}  {}\n",
                    s.link("query"),
                    arrow(false),
                    s.dim(&format!("q='{}'", q.q))
                ));
            }
        }
        out
    }
}

#[cfg(all(test, feature = "tui"))]
mod tests {
    use super::*;

    /// <tyr-item id="8a6c97ca-532b-47ef-8369-c55c34ca2b3d" type="unittest">
    /// Rendered text: emphasis becomes terminal styles and a link a clickable OSC 8
    /// hyperlink around its underlined label, also when wrapped over two lines; without
    /// styles the same text and layout remain, with no escape codes.
    /// <tyr-link type="verifies" target="851253dd-d6a6-413a-9a1a-32f72f81719b"></tyr-link>
    /// </tyr-item>
    #[test]
    fn rendered_text_and_links() {
        let md = "### Title\n\nSee **bold** and [the long link label](https://a.org/x) or <https://b.org>.";
        let on = Styles {
            color: true,
            tools: false,
        };
        let lines = rendered_markdown(md, 30, &on).join("\n");
        assert!(lines.contains("\x1b[1m"), "{lines:?}");
        assert!(lines.contains("\x1b]8;;https://a.org/x\x1b\\"), "{lines:?}");
        assert!(lines.contains("\x1b]8;;https://b.org\x1b\\"), "{lines:?}");
        // The label wraps over two lines: both parts link to the same address.
        assert_eq!(
            lines.matches("\x1b]8;;https://a.org/x").count(),
            2,
            "{lines:?}"
        );
        let off = rendered_markdown(md, 30, &Styles::PLAIN).join("\n");
        assert!(!off.contains('\x1b'), "{off:?}");
        assert!(
            off.starts_with("Title\n\nSee bold and the long link"),
            "{off:?}"
        );
        assert!(!off.contains("**") && !off.contains("]("), "{off:?}");
        assert_eq!(hyperlink(&Styles::PLAIN, "https://x", "x"), "x");
    }
}
