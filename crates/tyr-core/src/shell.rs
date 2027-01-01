//! A word of a command that tyr shows, written so that the shell it is pasted into hands tyr
//! exactly that word (ADR 0075).
//!
//! On Linux and macOS each caller quotes for a POSIX shell in the way it always had. On Windows
//! nobody knows whether a command lands in PowerShell or in `cmd.exe`, so there is one form that
//! both read alike ([`windows_word`]).

use std::sync::atomic::{AtomicBool, Ordering};

/// The word that makes PowerShell hand over the rest of the line as it stands. `cmd.exe` knows
/// no such word and gives it to tyr, which leaves it out ([`arguments`]).
pub const VERBATIM: &str = "--%";

/// Whether the computer with the project runs Windows.
static WINDOWS: AtomicBool = AtomicBool::new(cfg!(windows));

/// Whether commands are written for the shells of Windows.
pub fn on_windows() -> bool {
    WINDOWS.load(Ordering::Relaxed)
}

/// For the browser app, which runs on another computer perhaps: commands are for the one where
/// the project is, as the server says it.
pub fn set_windows(windows: bool) {
    WINDOWS.store(windows, Ordering::Relaxed);
}

/// The arguments tyr was started with, its own name first, without [`VERBATIM`] on Windows.
pub fn arguments() -> Vec<std::ffi::OsString> {
    (std::env::args_os())
        .filter(|a| !cfg!(windows) || a != VERBATIM)
        .collect()
}

/// `text` as one word of a command: [`windows_word`] on Windows, elsewhere what `posix` makes.
pub fn word(text: &str, posix: impl FnOnce(&str) -> String) -> String {
    match on_windows() {
        true => windows_word(text),
        false => posix(text),
    }
}

/// `text` for a POSIX shell: as it is when it holds only letters, digits and characters of
/// `plain`, else in single quotes.
pub fn single_quoted(text: &str, plain: &str) -> String {
    match !text.is_empty() && is_plain(text, plain) {
        true => text.to_string(),
        false => format!("'{}'", text.replace('\'', "'\\''")),
    }
}

/// Whether `text` holds only letters, digits and characters of `plain`.
pub fn is_plain(text: &str, plain: &str) -> bool {
    text.chars()
        .all(|c| c.is_alphanumeric() || plain.contains(c))
}

/// `flag=value` as one word of a command, for a value that may begin with `-`. `posix` writes
/// the value.
pub fn joined(flag: &str, value: &str, posix: impl FnOnce(&str) -> String) -> String {
    if !on_windows() {
        return format!("{flag}={}", posix(value));
    }
    windows_joined(flag, value)
}

fn windows_joined(flag: &str, value: &str) -> String {
    match bare(value) && !value.contains(',') {
        true => format!("{flag}={value}"),
        false => windows_quoted(&format!("{flag}={value}")),
    }
}

/// `text` as one word for Windows PowerShell 5.1, PowerShell 7 and `cmd.exe`: as it is; in
/// double quotes; or, where PowerShell would read something in those, after [`VERBATIM`] and with
/// each double quote doubled, which `cmd.exe` and PowerShell then both pass on untouched.
///
/// What no form can hold is left out with all after it, and `…` is written: a second line, which
/// `cmd.exe` would run as a command of its own, and [`unwritable`]'s other case.
pub fn windows_word(text: &str) -> String {
    // PowerShell reads a `~` or `#` that begins a word, and parts `-a.b` and `-a,b` in two.
    let flag = text.starts_with('-');
    let read = text.starts_with(['~', '#'])
        || (flag && text.contains(','))
        || (flag && !text.starts_with("--") && text.contains(['.', ':']));
    match bare(text) && !read {
        true => text.to_string(),
        false => windows_quoted(text),
    }
}

/// Whether both shells read `text` as it stands, but for what it begins with.
fn bare(text: &str) -> bool {
    // PowerShell leaves the commas between words to a program, but makes a list of numbers.
    let word = |part: &str| part.starts_with(char::is_alphabetic);
    let commas = !text.contains(',') || text.split(',').all(word);
    !text.is_empty() && commas && is_plain(text, r"-_./\:=+~,#")
}

/// What PowerShell takes for a double quote, besides `"`.
const CURLY: [char; 3] = ['“', '”', '„'];

/// Where `text` holds what one of the shells would run as another command in every form: a line
/// break, or a `|` or `&&` after an odd number of curly quotes, at which PowerShell takes the
/// quotes for closed, also after [`VERBATIM`].
fn unwritable(text: &str) -> Option<usize> {
    let mut odd = false;
    text.char_indices().find_map(|(at, c)| {
        odd ^= CURLY.contains(&c);
        let ends = matches!(c, '\n' | '\r') || (odd && (c == '|' || text[at..].starts_with("&&")));
        ends.then_some(at)
    })
}

fn windows_quoted(text: &str) -> String {
    let first;
    let text = match unwritable(text) {
        Some(end) => {
            first = format!("{}…", &text[..end]);
            &first
        }
        None => text,
    };
    // PowerShell ends a string at the curly quotes too. An empty word, and one with a `\` at its
    // end, reach a program otherwise from Windows PowerShell 5.1 than from PowerShell 7.
    let verbatim = text.is_empty()
        || text.ends_with('\\')
        || text.contains(['"', '$', '`'])
        || text.contains(CURLY)
        || variable(text);
    if !verbatim {
        return format!("\"{text}\"");
    }
    let mut out = format!("{VERBATIM} \"");
    let mut slashes = 0;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '\\' => slashes += 1,
            // A program halves the `\` before a quote.
            '"' => {
                out.push_str(&"\\".repeat(slashes));
                out.push('"');
                slashes = 0;
            }
            _ => slashes = 0,
        }
        out.push(c);
        // `%NAME%` is a variable, in quotes too: a quote in the name makes it none that exists.
        if c == '%'
            && variable(&text[at..])
            && let Some((_, n)) = chars.next_if(|(_, n)| names_variable(*n))
        {
            out.push_str(&format!("\"{n}\""));
        }
    }
    out.push_str(&"\\".repeat(slashes));
    out.push('"');
    out
}

/// Whether `text` may hold a `%NAME%`.
fn variable(text: &str) -> bool {
    text.match_indices('%').any(|(at, _)| {
        let rest = &text[at + 1..];
        rest.starts_with(names_variable) && rest.contains('%')
    })
}

fn names_variable(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// The words of `line` as a Windows program is given them (Rust's standard library and
/// Microsoft's C runtime split alike), without [`VERBATIM`].
pub fn windows_words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut word: Option<String> = None;
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            ' ' | '\t' if !quoted => out.extend(word.take()),
            '\\' => {
                let mut n = 1;
                while chars.next_if_eq(&'\\').is_some() {
                    n += 1;
                }
                let word = word.get_or_insert_default();
                if chars.peek() != Some(&'"') {
                    word.push_str(&"\\".repeat(n));
                    continue;
                }
                word.push_str(&"\\".repeat(n / 2));
                if n % 2 == 1 {
                    word.extend(chars.next());
                }
            }
            '"' if quoted && chars.next_if_eq(&'"').is_some() => {
                word.get_or_insert_default().push('"');
            }
            '"' => {
                quoted = !quoted;
                word.get_or_insert_default();
            }
            c => word.get_or_insert_default().push(c),
        }
    }
    out.extend(word);
    out.retain(|w| w != VERBATIM);
    out
}

/// `command`, whose words are quoted for a POSIX shell, as this computer writes them: what a test
/// or a case of `tyr self-test` expects, which is written once for every system.
pub fn command_here(command: &str) -> String {
    match on_windows() {
        true => windows_command(command),
        false => command.to_string(),
    }
}

/// `text` with each command in backticks as [`command_here`] gives it.
pub fn commands_here(text: &str) -> String {
    if !on_windows() {
        return text.to_string();
    }
    let parts =
        text.split('`')
            .enumerate()
            .map(|(n, part)| match n % 2 == 1 && part.starts_with("tyr ") {
                true => windows_command(part),
                false => part.to_string(),
            });
    parts.collect::<Vec<_>>().join("`")
}

/// `command` with each quoted word as [`windows_word`] writes it; one that is written for
/// Windows already is left.
fn windows_command(command: &str) -> String {
    if command.contains(&format!("{VERBATIM} ")) {
        return command.to_string();
    }
    let mut out = String::new();
    let mut rest = command;
    while !rest.is_empty() {
        let mut quote = None;
        let mut escaped = false;
        let end = rest.find(|c: char| {
            match (quote, c) {
                _ if escaped => escaped = false,
                (Some('\''), '\\') => {}
                (_, '\\') => escaped = true,
                (Some(q), c) if q == c => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, ' ') => return true,
                _ => {}
            }
            false
        });
        let (word, after) = rest.split_at(end.unwrap_or(rest.len()));
        match crate::api::events::results::posix_words(word).as_deref() {
            Ok([w]) if word.contains(['"', '\'']) => out.push_str(&windows_word(w)),
            _ => out.push_str(word),
        }
        let spaces = after.len() - after.trim_start_matches(' ').len();
        out.push_str(&after[..spaces]);
        rest = &after[spaces..];
    }
    out
}

#[cfg(test)]
mod tests;
