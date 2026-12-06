//! The logo above tyr's top-level help: Tyr's rune (ᛏ, two arms meeting the top of a stem,
//! which also reads as a trace going upstream), beside the name. The rune is drawn, not
//! written as its own character: few terminal fonts have the runic letters.

use anstyle::{AnsiColor, Style};

/// The logo in three lines, with colour codes (the writer removes them when colour is
/// not wanted). `unicode` selects line-drawing characters; without it the same shape is
/// drawn in ASCII.
pub fn logo(unicode: bool) -> String {
    let rune: [&str; 3] = if unicode {
        [" ╱│╲ ", "╱ │ ╲", "  │  "]
    } else {
        [" /|\\ ", "/ | \\", "  |  "]
    };
    let mark = AnsiColor::Cyan.on_default().bold();
    let name = Style::new().bold();
    let dim = Style::new().dimmed();
    let version = env!("CARGO_PKG_VERSION");
    let beside = [
        String::new(),
        format!("    {name}tyr{name:#}  {dim}{version}{dim:#}"),
        format!("    {dim}Type Your Requirements{dim:#}"),
    ];
    let mut out = String::new();
    for (rune, beside) in rune.iter().zip(beside) {
        // No blanks at the end of a line.
        let rune = if beside.is_empty() {
            rune.trim_end()
        } else {
            rune
        };
        out.push_str(&format!("   {mark}{rune}{mark:#}{beside}\n"));
    }
    out
}

/// Whether the terminal can be expected to show characters outside ASCII: on Unix, when
/// the locale's character set is UTF-8 (`LC_ALL`, else `LC_CTYPE`, else `LANG`);
/// elsewhere, yes.
pub fn unicode_locale() -> bool {
    if !cfg!(unix) {
        return true;
    }
    let get = |name: &str| std::env::var(name).ok().filter(|v| !v.is_empty());
    is_utf8(
        get("LC_ALL")
            .or_else(|| get("LC_CTYPE"))
            .or_else(|| get("LANG"))
            .as_deref(),
    )
}

/// Whether a locale name such as `en_US.UTF-8` names the UTF-8 character set.
fn is_utf8(locale: Option<&str>) -> bool {
    locale.is_some_and(|l| {
        let l = l.to_ascii_lowercase();
        l.contains("utf-8") || l.contains("utf8")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The logo without its colour codes.
    fn plain(unicode: bool) -> String {
        let mut out = String::new();
        let text = logo(unicode);
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c == '\x1b' {
                // Skip to the end of the code.
                for c in chars.by_ref() {
                    if c == 'm' {
                        break;
                    }
                }
            } else {
                out.push(c);
            }
        }
        out
    }

    /// <tyr-item id="b7514391-a62c-4460-ac2c-428eb083dac5" type="unittest">
    /// The logo is three lines in both forms: the rune with its arms meeting the top of
    /// the stem, the name with the version beside it and the tagline below, coloured, with
    /// only ASCII in the plain form; the locale decides which form is used.
    /// <tyr-link type="verifies" target="f07d5a75-15d9-4744-bfb8-86a2c3bcac42"></tyr-link>
    /// </tyr-item>
    #[test]
    fn logo_forms() {
        let version = env!("CARGO_PKG_VERSION");
        assert_eq!(
            plain(false),
            format!("    /|\\\n   / | \\    tyr  {version}\n     |      Type Your Requirements\n")
        );
        assert_eq!(
            plain(true),
            format!("    ╱│╲\n   ╱ │ ╲    tyr  {version}\n     │      Type Your Requirements\n")
        );
        assert!(plain(false).is_ascii());
        for unicode in [false, true] {
            let p = plain(unicode);
            let lines: Vec<&str> = p.lines().collect();
            assert_eq!(lines.len(), 3);
            // The stem is in the same column on every line, the arms beside its top.
            let col = |l: &str| l.chars().position(|x| x == '|' || x == '│');
            assert!(lines.iter().all(|l| col(l) == Some(5)), "{p}");
            let arms: Vec<usize> = lines[..2]
                .iter()
                .map(|l| l.chars().position(|x| x == '/' || x == '╱').unwrap())
                .collect();
            assert_eq!(arms, [4, 3]);
            assert!(lines.iter().all(|l| !l.ends_with(' ')));
            // Coloured: the writer takes the codes out when they are not wanted.
            assert!(logo(unicode).contains("\x1b[1m\x1b[36m") || logo(unicode).contains("\x1b["));
        }

        assert!(is_utf8(Some("en_US.UTF-8")) && is_utf8(Some("sv_SE.utf8")));
        assert!(!is_utf8(Some("C")) && !is_utf8(Some("POSIX")) && !is_utf8(None));
        assert!(!is_utf8(Some("en_US.ISO-8859-1")));
    }
}
