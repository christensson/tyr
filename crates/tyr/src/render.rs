//! Text output of command results for the terminal and for MCP's text content.
//!
//! Results are plain data in tyr-core; how they read as text is a frontend concern.

use anstyle::{AnsiColor, Style};
use tyr_core::api::ItemSummary;
use tyr_core::api::check::CheckResult;
use tyr_core::api::coverage::{CoverageResult, RuleCoverage};
use tyr_core::api::create::{CreateManyResult, CreateOutput, CreateResult};
use tyr_core::api::delete::DeleteResult;
use tyr_core::api::document::{DocResult, EditDocResult};
use tyr_core::api::history::{
    Change, ChangedItem, CommitLog, ImpactResult, LogEnd, LogResult, LogStart,
};
use tyr_core::api::info::InfoResult;
use tyr_core::api::init::InitResult;
use tyr_core::api::link::LinkResult;
use tyr_core::api::list::{LinkView, ListResult, RefView, ShowResult, TraceNode, TraceResult};
use tyr_core::api::obsolete::ObsoleteResult;
use tyr_core::api::projects::{ProjectsResult, Role};
use tyr_core::api::reference::RefResult;
use tyr_core::api::review::ReviewResult;
use tyr_core::api::set::SetResult;
use tyr_core::diagnostic::Severity;
use tyr_core::graph::value_text;
use tyr_core::vcs::Commit;

mod check;
mod coverage;
mod create;
mod doc;
mod history;
mod info;
mod init;
mod link;
mod list;
mod pins;
mod projects;
mod refs;
mod review;
mod set;
mod show;
mod tools;
mod trace;
mod writes;

pub use doc::{DocList, LayoutItem, doc_about, layout_text};
pub use history::{commit_log_text, log_empty_text, log_end_text, log_start_text, model_lines};
use info::coverage_lines;
pub use info::coverage_verdict;
pub use pins::pin_text;
use review::review_suffix;
#[cfg(feature = "tui")]
pub use show::rendered_markdown;
#[cfg(feature = "mcp")]
pub use tools::TOOL_PREFIX;
pub use tools::for_tools;
use trace::{arrow, broken};

/// A result that can be shown as text.
pub trait Text {
    fn text(&self, s: &Styles) -> String;
}

/// `tyr link` and `tyr unlink` share a result; `removing` selects the wording.
pub trait LinkText {
    fn text(&self, s: &Styles, removing: bool) -> String;
}

/// An item on one line: `REQ-1 1a2b3c4d sw_req  Title`.
pub trait OneLine {
    fn one_line(&self, s: &Styles) -> String;
}

/// `path` with the user's home directory written as `~`, for display.
fn tilde(path: &str) -> String {
    let home = std::env::var("HOME")
        .or_else(|_| std::env::var("USERPROFILE"))
        .unwrap_or_default();
    match path.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && rest.starts_with(['/', '\\']) => format!("~{rest}"),
        _ => path.to_string(),
    }
}

/// The heading of a section of `info`, padded so that the values line up.
fn heading(s: &Styles, h: &str) -> String {
    format!(
        "{}{}",
        s.bold(h),
        " ".repeat(12usize.saturating_sub(h.chars().count()))
    )
}

/// Rows `  name  n`, the numbers right-aligned after the longest name.
fn count_rows(rows: &[(String, usize)], name: impl Fn(&str) -> String) -> String {
    let w = rows
        .iter()
        .map(|(k, _)| k.chars().count())
        .max()
        .unwrap_or(0);
    rows.iter()
        .map(|(k, n)| {
            format!(
                "  {}{} {n:>5}\n",
                name(k),
                " ".repeat(w - k.chars().count())
            )
        })
        .collect()
}

pub fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

/// What `check` now reports about the items a write touched, one indented line each in the
/// warning colour (`code: message`).
fn findings_text(s: &Styles, findings: &[String]) -> String {
    findings
        .iter()
        .map(|m| format!("  {}\n", s.warn(&s.cmd(m))))
        .collect()
}

/// A value of several lines as its first line and how many there are (ADR 0027); a
/// value of one line as it is.
pub fn first_line_of(v: &str) -> String {
    let n = v.lines().count();
    if n <= 1 {
        return v.to_string();
    }
    format!("{} … ({n} lines)", v.lines().next().unwrap_or(""))
}

/// How `tyr show` shows an item's text, in the TUI's words: as written, or rendered.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextMode {
    /// Exactly as written.
    Plain,
    /// Rendered as the TUI's Markdown view does, wrapped to this many columns.
    Rendered { width: usize },
}

/// A clickable link (OSC 8) around `text`, when styles are on; the terminal opens `url` on
/// a click (often with Ctrl or Cmd held). Terminals that do not know it show the text.
/// An address holding a control character is left out, the text shown alone: an escape
/// in it would end the sequence early and reach the terminal as a command of its own.
pub fn hyperlink(s: &Styles, url: &str, text: &str) -> String {
    if s.color && !url.chars().any(char::is_control) {
        format!("\x1b]8;;{url}\x1b\\{text}\x1b]8;;\x1b\\")
    } else {
        text.to_string()
    }
}

/// `tyr show`'s output with the item's text plain or rendered (see [`TextMode`]).
pub trait ShowText {
    fn text_as(&self, s: &Styles, mode: TextMode) -> String;
}

/// Text styling. With `color: false` every helper returns plain text.
#[derive(Clone, Copy)]
pub struct Styles {
    pub color: bool,
    /// Over MCP: a command in tyr's own messages is named as its tool ([`for_tools`]).
    pub tools: bool,
}

impl Styles {
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub const PLAIN: Styles = Styles {
        color: false,
        tools: false,
    };
    /// Plain, and with commands in tyr's messages named as MCP tools.
    #[cfg_attr(not(feature = "mcp"), allow(dead_code))]
    pub const TOOLS: Styles = Styles {
        color: false,
        tools: true,
    };

    /// A message of tyr's own: over MCP its commands named as tools.
    pub fn cmd(&self, msg: &str) -> String {
        if self.tools {
            for_tools(msg)
        } else {
            msg.to_string()
        }
    }

    pub fn paint(&self, style: Style, t: &str) -> String {
        if self.color {
            format!("{style}{t}{style:#}")
        } else {
            t.to_string()
        }
    }
    pub fn id(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default(), t)
    }
    pub fn key(&self, t: &str) -> String {
        self.paint(AnsiColor::Cyan.on_default().bold(), t)
    }
    pub fn ty(&self, t: &str) -> String {
        self.paint(AnsiColor::Magenta.on_default(), t)
    }
    pub fn dim(&self, t: &str) -> String {
        self.paint(Style::new().dimmed(), t)
    }
    pub fn bold(&self, t: &str) -> String {
        self.paint(Style::new().bold(), t)
    }
    pub fn err(&self, t: &str) -> String {
        self.paint(AnsiColor::Red.on_default().bold(), t)
    }
    pub fn warn(&self, t: &str) -> String {
        self.paint(AnsiColor::Yellow.on_default().bold(), t)
    }
    pub fn ok(&self, t: &str) -> String {
        self.paint(AnsiColor::Green.on_default().bold(), t)
    }
    pub fn link(&self, t: &str) -> String {
        self.paint(AnsiColor::Blue.on_default(), t)
    }
}

/// How a link looks: underlined in the link colour, as in the TUI.
pub fn link_style() -> Style {
    AnsiColor::Blue.on_default().underline()
}

/// Width available for output, if stdout is a terminal.
pub fn terminal_width() -> Option<usize> {
    use std::io::IsTerminal;
    if !std::io::stdout().is_terminal() {
        return None;
    }
    #[cfg(feature = "tui")]
    if let Ok((w, _)) = ratatui::crossterm::terminal::size() {
        return Some(w as usize);
    }
    std::env::var("COLUMNS").ok()?.parse().ok()
}

/// Truncate to `max` characters, ending in `…` when cut.
pub fn truncate(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    if max == 0 {
        return String::new();
    }
    let mut out: String = s.chars().take(max - 1).collect();
    out.push('…');
    out
}

impl OneLine for ItemSummary {
    /// `REQ-1 1a2b3c4d sw_req  Title`
    fn one_line(&self, s: &Styles) -> String {
        let key = self
            .key
            .as_deref()
            .map(|k| format!("{} ", s.key(k)))
            .unwrap_or_default();
        format!(
            "{key}{} {}  {}{}{}",
            s.id(&self.short_id),
            s.ty(&self.item_type),
            self.title,
            if self.obsolete {
                format!(" {}", s.dim("(obsolete)"))
            } else {
                String::new()
            },
            // An item of another project.
            match &self.project {
                Some(p) => format!("  {}", s.dim(&format!("[{p}]"))),
                None => String::new(),
            }
        )
    }
}

/// Milliseconds with a precision that suits their size.
fn ms(v: f64) -> String {
    if v >= 100.0 {
        format!("{v:.0}")
    } else if v >= 10.0 {
        format!("{v:.1}")
    } else {
        format!("{v:.2}")
    }
}

/// A byte count in B, kB or MB.
fn bytes(n: u64) -> String {
    match n {
        0..1_000 => format!("{n} B"),
        1_000..1_000_000 => format!("{:.1} kB", n as f64 / 1e3),
        _ => format!("{:.1} MB", n as f64 / 1e6),
    }
}

// The renderer comes with the TUI.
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

    /// <tyr-item id="0f040550-4073-4044-a629-21209300d1f5" type="unittest">
    /// A link whose address holds a control character (an escape, a bell, a line break) is
    /// shown as its text alone: nothing of the address reaches the terminal.
    /// <tyr-link type="verifies" target="43eab1f9-4683-46d5-a854-d8a373f59ed0"></tyr-link>
    /// </tyr-item>
    #[test]
    fn hyperlinks_hold_no_control_characters() {
        let on = Styles {
            color: true,
            tools: false,
        };
        assert_eq!(
            hyperlink(&on, "https://example.com/a", "a"),
            "\x1b]8;;https://example.com/a\x1b\\a\x1b]8;;\x1b\\"
        );
        for url in [
            "https://example.com/\x1b]2;title\x07",
            "https://example.com/\x07",
            "https://example.com/\n",
            "https://example.com/\u{9b}",
        ] {
            assert_eq!(hyperlink(&on, url, "text"), "text", "{url:?}");
        }
    }
}

/// `1 item`, `2 items`.
fn count_of(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}
