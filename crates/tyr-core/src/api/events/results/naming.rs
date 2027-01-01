//! The files of a run named in a UI: one line of text, quoted as in a shell (ADR 0060).

use crate::Result;
use crate::api::posix_word;
use crate::bail;

/// The names in `line`, as a shell would hand them to `tyr events`; it expands nothing, and
/// `tyr` looks up the patterns.
pub fn names(line: &str) -> Result<Vec<String>> {
    split(line, cfg!(windows))
}

/// The line that [`names`] reads as `paths`: in the form tyr reads on every system, not the one
/// of this computer's shells.
pub fn line(paths: &[String]) -> String {
    let words = paths.iter().map(|p| posix_word(p.trim()));
    words.collect::<Vec<_>>().join(" ")
}

/// The words of `line` as a POSIX shell reads it.
pub(crate) fn posix_words(line: &str) -> Result<Vec<String>> {
    split(line, false)
}

/// On Windows `\` parts a path: there it only escapes a quote.
fn split(line: &str, windows: bool) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quote = None;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let escapes = c == '\\' && quote != Some('\'');
        let next = chars.peek().copied();
        let escaped = next.filter(|n| match (quote, windows) {
            _ if !escapes => false,
            (_, true) => matches!(n, '"' | '\''),
            (Some(_), false) => matches!(n, '"' | '\\' | '$' | '`'),
            (None, false) => true,
        });
        if let Some(n) = escaped {
            word.get_or_insert_default().push(n);
            chars.next();
            continue;
        }
        match c {
            _ if quote == Some(c) => quote = None,
            '"' | '\'' if quote.is_none() => {
                quote = Some(c);
                word.get_or_insert_default();
            }
            c if quote.is_none() && c.is_whitespace() => out.extend(word.take()),
            c => word.get_or_insert_default().push(c),
        }
    }
    if let Some(q) = quote {
        bail!(InvalidInput, "the quote {q} is not closed");
    }
    out.extend(word);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="b9644795-d28d-460a-a6a4-68135f81358f" type="unittest">
    /// A line of file names is read as a shell reads it: blanks part names but in quotes or after
    /// a `\`, which on Windows parts a path instead; a pattern stays as it is, a quote left open
    /// is refused, and the line tyr writes for odd names is read back as them.
    /// <tyr-link type="verifies" target="efd732e5-ed21-4543-94f5-3d03e3e86611"></tyr-link>
    /// </tyr-item>
    #[test]
    fn names_are_read_as_a_shell_reads_them() {
        let all = |line: &str, windows| split(line, windows).unwrap();
        assert_eq!(all("", false), Vec::<String>::new());
        assert_eq!(all("  a.log\t'b c.log' ", false), ["a.log", "b c.log"]);
        assert_eq!(all(r#""b c"/*.xml d\ e"#, false), ["b c/*.xml", "d e"]);
        assert_eq!(all(r#"'$a' "\$b\c" ''"#, false), ["$a", r"$b\c", ""]);
        assert_eq!(all(r"C:\logs\*.xml", true), [r"C:\logs\*.xml"]);
        for (open, q) in [("'a b", '\''), ("a\"b", '"')] {
            let e = split(open, false).unwrap_err().message;
            assert_eq!(e, format!("the quote {q} is not closed"));
        }
        // What the command shown quotes is read back.
        let odd = [
            "a b",
            "it's",
            "$x`!",
            r"C:\a b\*",
            "x\"y",
            "å.log",
            "[a-c]?.xml",
        ];
        let odd = odd.map(str::to_string);
        for windows in [false, true] {
            assert_eq!(split(&line(&odd), windows).unwrap(), odd);
        }
    }
}
