//! The few Markdown rules the core needs, shared with the frontends that render Markdown.

/// The alert types GitHub and GitLab know, in their spelling for a label.
pub const ALERT_TYPES: [&str; 5] = ["Note", "Tip", "Important", "Warning", "Caution"];

/// The alert a quote's first line (without its `>`) opens: `[!NOTE]`, the type in any
/// case, optionally followed by a title as GitLab allows. Gives (type as in
/// [`ALERT_TYPES`], title).
pub fn alert(first_line: &str) -> Option<(&'static str, &str)> {
    let rest = first_line.trim().strip_prefix("[!")?;
    let end = rest.find(']')?;
    let kind = &rest[..end];
    let label = ALERT_TYPES.iter().find(|t| t.eq_ignore_ascii_case(kind))?;
    Some((label, rest[end + 1..].trim()))
}

/// The text with every alert left out: a quote block whose first line opens an alert.
/// Alerts are informative (notes, warnings), so what a requirement obliges is outside
/// them. Code blocks are left as they are.
pub fn without_alerts(text: &str) -> String {
    let mut out = String::new();
    let mut fence: Option<String> = None;
    let mut in_alert = false;
    for line in text.lines() {
        let t = line.trim_start();
        if let Some(f) = &fence {
            if t.starts_with(f.as_str()) {
                fence = None;
            }
        } else if t.starts_with("```") || t.starts_with("~~~") {
            fence = Some(t[..3].to_string());
            in_alert = false;
        } else if let Some(q) = t.strip_prefix('>') {
            if !in_alert && alert(q).is_some() {
                in_alert = true;
            }
            if in_alert {
                continue;
            }
        } else {
            in_alert = false;
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// An ATX heading (`## Title`): (level, text without the hashes).
pub fn heading(line: &str) -> Option<(usize, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let level = t.bytes().take_while(|&b| b == b'#').count();
    if !(1..=6).contains(&level) {
        return None;
    }
    let rest = &t[level..];
    if !rest.is_empty() && !rest.starts_with([' ', '\t']) {
        return None;
    }
    // Optional closing hashes.
    let rest = rest.trim();
    let rest = rest.trim_end_matches('#').trim_end();
    Some((level, rest))
}

/// A code fence line: (fence character, its count, the info string).
pub fn fence(line: &str) -> Option<(char, usize, &str)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let c = t.chars().next()?;
    if c != '`' && c != '~' {
        return None;
    }
    let n = t.chars().take_while(|&x| x == c).count();
    (n >= 3).then(|| (c, n, t[n..].trim()))
}

/// Markdown links (label and address, also images and `[label][ref]`), autolinks
/// (`<https://…>`) and bare `http(s)://` addresses: text that is a link already, where a
/// reference or an autolink would nest links or break the address.
pub(crate) static LINKS: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
    regex::Regex::new(r"!?\[[^\]\n]*\]\([^)\n]*\)|\[[^\]\n]*\]\[[^\]\n]*\]|<[a-zA-Z][a-zA-Z0-9+.-]*:[^>\s]*>|https?://[^\s)>\]]+")
        .expect("valid regex")
});

/// The headings of a Markdown text, ATX and setext, outside code blocks: (0-based line,
/// level, text). An underlined (setext) heading is the paragraph above its underline: its
/// first line, its lines joined.
pub fn headings(text: &str) -> Vec<(usize, usize, String)> {
    heading_lines(text)
        .into_iter()
        .map(|(k, level, t)| (k, level, t.into_owned()))
        .collect()
}

/// [`headings`], their text borrowed from `text` where it is one line.
pub(crate) fn heading_lines(text: &str) -> Vec<(usize, usize, std::borrow::Cow<'_, str>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out = Vec::new();
    let mut in_fence: Option<(char, usize)> = None;
    // The first line of the paragraph of plain text open above, if any.
    let mut para: Option<usize> = None;
    for (k, line) in lines.iter().enumerate() {
        if let Some((c, n)) = in_fence {
            if let Some((c2, n2, rest)) = fence(line)
                && c2 == c
                && n2 >= n
                && rest.is_empty()
            {
                in_fence = None;
            }
            continue;
        }
        if let Some((c, n, _)) = fence(line) {
            in_fence = Some((c, n));
            para = None;
            continue;
        }
        if let Some((level, t)) = heading(line) {
            out.push((k, level, t.into()));
            para = None;
            continue;
        }
        if let Some(level) = setext_underline(line)
            && let Some(start) = para.take()
        {
            let t = if start + 1 == k {
                lines[start].trim().into()
            } else {
                let joined: Vec<&str> = lines[start..k].iter().map(|l| l.trim()).collect();
                joined.join(" ").into()
            };
            out.push((start, level, t));
            continue;
        }
        if paragraph_text(line) {
            para.get_or_insert(k);
        } else {
            para = None;
        }
    }
    out
}

/// A setext underline: `=` for level 1, two or more `-` for level 2, indented at most 3.
pub fn setext_underline(line: &str) -> Option<usize> {
    let t = line.trim();
    if line.len() - line.trim_start().len() > 3 || t.is_empty() {
        None
    } else if t.chars().all(|c| c == '=') {
        Some(1)
    } else if t.len() >= 2 && t.chars().all(|c| c == '-') {
        Some(2)
    } else {
        None
    }
}

/// A line of a paragraph's plain text, which an underline makes a heading: not blank,
/// a quote, a table row, a tag, a list item or a rule, nor indented as code.
pub fn paragraph_text(line: &str) -> bool {
    let t = line.trim_start();
    if t.is_empty() || line.len() - t.len() > 3 || t.starts_with(['>', '|', '<']) {
        return false;
    }
    let bullet = t.starts_with(['-', '*', '+'])
        && t[1..].chars().next().is_none_or(|c| c == ' ' || c == '\t');
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    let numbered = (1..=9).contains(&digits)
        && t[digits..].starts_with(['.', ')'])
        && t[digits + 1..]
            .chars()
            .next()
            .is_none_or(|c| c == ' ' || c == '\t');
    let compact: String = t.chars().filter(|c| !c.is_whitespace()).collect();
    let rule = compact.len() >= 3
        && (compact.chars().all(|c| c == '-')
            || compact.chars().all(|c| c == '*')
            || compact.chars().all(|c| c == '_'));
    !(bullet || numbered || rule)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="cadd9250-5138-442f-b4f0-c3333f9b69dd" type="unittest">
    /// Alerts are recognised in any case, with or without a title, and left out of the text
    /// the required words are counted in; other quotes and code blocks stay.
    /// <tyr-link type="verifies" target="ef293417-dbed-49b5-9b27-48318f77792a"></tyr-link>
    /// <tyr-link type="verifies" target="6aa6b00d-7adb-4937-ba28-cf19c78fad6d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn alerts() {
        assert_eq!(alert("[!NOTE]"), Some(("Note", "")));
        assert_eq!(
            alert(" [!warning] Data loss"),
            Some(("Warning", "Data loss"))
        );
        assert_eq!(alert("[!Caution]"), Some(("Caution", "")));
        assert_eq!(alert("[!TODO]"), None);
        assert_eq!(alert("[NOTE]"), None);
        assert_eq!(alert("text"), None);

        let text = "The system shall brake.\n\n> [!NOTE]\n> It must also beep.\n\n> A quote that must stay.\n\n```\n> [!NOTE]\n```\nAfter.\n";
        let w = without_alerts(text);
        assert!(w.contains("The system shall brake."));
        assert!(!w.contains("beep"));
        assert!(w.contains("A quote that must stay."));
        assert!(w.contains("```\n> [!NOTE]\n```"));
        assert!(w.contains("After."));
    }

    /// <tyr-item id="f3efeb70-92f8-482e-91e9-3afb3d29bf86" type="unittest">
    /// Headings are read outside code blocks, ATX and underlined; an underlined heading
    /// is a paragraph's plain text, named by its first line with its lines joined, never a
    /// quote, a table row, a tag or a list item above a rule.
    /// <tyr-link type="verifies" target="635e3fac-950b-43cd-a262-d4fc7b324ecf"></tyr-link>
    /// <tyr-link type="verifies" target="5d2507d1-1747-4821-b09d-16751d92d72d"></tyr-link>
    /// </tyr-item>
    #[test]
    fn headings_atx_and_underlined() {
        let text = concat!(
            "# Title\n",
            "\n",
            "```sh\n",
            "# not a heading\n",
            "```\n",
            "Setext\n",
            "------\n",
            "\n",
            "First line\n",
            "second line\n",
            "===\n",
            "\n",
            "> quote\n",
            "---\n",
            "\n",
            "| 1 | 2 |\n",
            "---\n",
            "\n",
            "- two\n",
            "---\n",
            "\n",
            "</tyr-list>\n",
            "---\n",
            "\n",
            "---\n",
            "    ## indented code\n",
        );
        let got = headings(text);
        let want = [
            (0, 1, "Title"),
            (5, 2, "Setext"),
            (8, 1, "First line second line"),
        ];
        assert_eq!(got, want.map(|(k, l, t)| (k, l, t.to_string())).to_vec());
    }
}
