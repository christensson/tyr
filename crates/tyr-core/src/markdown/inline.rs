//! What a formula is, one rule for every front end: `$…$` in a line, as GitHub and GitLab
//! find it, and a `$$` block. Text and money (`$5 or $10`, `$HOME/bin:$PATH`) are none.

/// A formula in a line: its source without the dollars, and its length with them, in bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Math<'a> {
    pub src: &'a str,
    pub len: usize,
}

/// The formula that starts at byte `i` of `text`, at a `$`. It opens where no letter, digit,
/// `$` or `\` stands before, and closes at the next `$` without a backslash, if no letter,
/// digit or `$` follows. A single `$` has no space on its inner side. `` $`…`$ `` (GitLab's)
/// ends at its own end, whatever is between; `$$…$$` in a line is a formula too.
pub fn math_at(text: &str, i: usize) -> Option<Math<'_>> {
    let rest = text.get(i..)?;
    if !rest.starts_with('$') {
        return None;
    }
    let before = text[..i].chars().next_back();
    if before.is_some_and(|c| c.is_alphanumeric() || matches!(c, '$' | '\\')) {
        return None;
    }
    if let Some(r) = rest.strip_prefix("$`") {
        let end = r.find("`$").filter(|e| *e > 0)?;
        return Some(Math {
            src: &r[..end],
            len: end + 4,
        });
    }
    let n = if rest.starts_with("$$") { 2 } else { 1 };
    let inner = &rest[n..];
    if inner.starts_with('$') || n == 1 && inner.starts_with(char::is_whitespace) {
        return None;
    }
    let end = closing(inner, &rest[..n])?;
    let src = &inner[..end];
    let after = inner[end + n..].chars().next();
    let closes = !(n == 1 && src.ends_with(char::is_whitespace))
        && !src.trim().is_empty()
        && !after.is_some_and(|c| c.is_alphanumeric() || c == '$');
    closes.then_some(Math {
        src,
        len: end + 2 * n,
    })
}

/// Where `mark` first stands in `s` without a backslash before it.
fn closing(s: &str, mark: &str) -> Option<usize> {
    let mut escaped = false;
    s.char_indices().find_map(|(k, c)| {
        let was = std::mem::take(&mut escaped);
        escaped = c == '\\' && !was;
        (!was && s[k..].starts_with(mark)).then_some(k)
    })
}

/// The `$$` block that starts on line `i`: its source, and the line after it. It goes from a
/// line that starts with `$$` to the first `$$` after that, which ends its line; a blank
/// line before that, or text after it, and there is no block.
pub fn math_block(lines: &[&str], i: usize) -> Option<(String, usize)> {
    let first = lines.get(i)?;
    let open = first.trim_start_matches(' ');
    if first.len() - open.len() > 3 {
        return None;
    }
    let mut line = open.strip_prefix("$$")?;
    let mut src = Vec::new();
    for (k, next) in (i + 1..).zip(lines[i + 1..].iter().map(Some).chain([None])) {
        if let Some(end) = closing(line, "$$") {
            src.push(&line[..end]);
            let src = src.join("\n").trim().to_string();
            return (line[end + 2..].trim().is_empty() && !src.is_empty()).then_some((src, k));
        }
        src.push(line);
        line = next.filter(|l| !l.trim().is_empty())?;
    }
    None
}

/// Texts and the formulas in each, for the test of every front end that reads them.
pub const MATH_CASES: &[(&str, &[&str])] = &[
    ("the distance $d = v^2 / (2a)$ or", &["$d = v^2 / (2a)$"]),
    (r"$S = \{1, 2\}$", &[r"$S = \{1, 2\}$"]),
    (r"at $5\,\%$, no more", &[r"$5\,\%$"]),
    (r"$`t_{react} \le 150`$ ms", &[r"$`t_{react} \le 150`$"]),
    ("$`a $ b`$c", &["$`a $ b`$"]),
    ("($x$), **$y$** and $z$.", &["$x$", "$y$", "$z$"]),
    (r"$a \$ b$", &[r"$a \$ b$"]),
    ("$a*b*c$ and $a_b$", &["$a*b*c$", "$a_b$"]),
    ("in a line $$x + y$$ too", &["$$x + y$$"]),
    ("$å$ då", &["$å$"]),
    // By the rule a formula, though it was meant as money.
    ("$5 now, later 10$", &["$5 now, later 10$"]),
    ("$5 or $10", &[]),
    ("US$5 to US$6", &[]),
    ("$HOME/bin:$PATH", &[]),
    ("$x$y", &[]),
    ("$x$5", &[]),
    ("$x$$y$", &[]),
    ("a$x$", &[]),
    ("$ x $", &[]),
    ("$x $", &[]),
    (r"\$5 and x\$", &[]),
    (r"\$x$", &[]),
    ("$", &[]),
    ("$$", &[]),
    ("$$$$", &[]),
    ("$$ $$", &[]),
    ("$``$", &[]),
    ("$x", &[]),
];

/// Texts and the source of the `$$` block each starts with, and how many lines it has.
pub const BLOCK_CASES: &[(&str, Option<(&str, usize)>)] = &[
    ("$$\na = b\n$$", Some(("a = b", 3))),
    ("$$ x $$", Some(("x", 1))),
    ("$$x\n= y$$\nafter", Some(("x\n= y", 2))),
    ("   $$\n- a\n# b\n$$  \n", Some(("- a\n# b", 4))),
    ("$$\na\n\nb\n$$", None),
    ("$$x$$ is text", None),
    ("$$x$$ and $$y$$", None),
    ("$$\na", None),
    ("$$\n$$", None),
    ("$$", None),
    ("    $$\nx\n$$", None),
    ("$x$", None),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="d203475f-4cd4-4ac4-939b-137125aecd1d" type="unittest">
    /// A formula is found as on GitHub and GitLab: `$…$` with no space inside and no letter,
    /// digit or `$` outside, ``$`…`$``, `$$…$$` in a line, and a `$$` block up to the `$$` that
    /// ends a line, with no blank line in it. Prices, `$HOME/bin:$PATH` and `\$` are text.
    /// <tyr-link type="verifies" target="9c81582d-9ad6-49a8-a8b2-9796a012f478"></tyr-link>
    /// </tyr-item>
    #[test]
    fn formulas_are_found_by_one_rule() {
        for (text, want) in MATH_CASES {
            let mut found = Vec::new();
            let mut i = 0;
            while i < text.len() {
                let n = match math_at(text, i) {
                    Some(m) => {
                        assert!(text[i..i + m.len].contains(m.src));
                        found.push(&text[i..i + m.len]);
                        m.len
                    }
                    None => text[i..].chars().next().map_or(1, char::len_utf8),
                };
                i += n;
            }
            assert_eq!(found, *want, "{text}");
        }
        for (text, want) in BLOCK_CASES {
            let lines: Vec<&str> = text.split('\n').collect();
            let found = math_block(&lines, 0);
            let want = want.map(|(src, n)| (src.to_string(), n));
            assert_eq!(found, want, "{text}");
        }
        assert_eq!(math_at("x", 5), None);
        assert_eq!(math_block(&[], 0), None);
    }
}
