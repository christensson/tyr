//! A word of a command that tyr shows, written so that the shell it is pasted into hands tyr
//! exactly that word (ADR 0075).
//!
//! On Linux and macOS each caller quotes for a POSIX shell in the way it always had. On Windows
//! nobody knows whether a command lands in PowerShell or in `cmd.exe`, so there is one form that
//! both read alike ([`windows_word`]).

use std::cell::Cell;
use std::fmt::{Arguments, Display, Formatter, Write};

/// The word that makes PowerShell hand over the rest of the line as it stands. `cmd.exe` knows
/// no such word and gives it to tyr, which leaves it out ([`arguments`]).
pub const VERBATIM: &str = "--%";

thread_local! {
    /// Whether the computer with the project runs Windows. Only the browser app, which has one
    /// thread, and tests ([`as_on_windows`]) set it.
    static WINDOWS: Cell<bool> = const { Cell::new(cfg!(windows)) };
}

/// Whether commands are written for the shells of Windows.
pub fn on_windows() -> bool {
    WINDOWS.get()
}

/// For the browser app, which runs on another computer perhaps: commands are for the one where
/// the project is, as the server says it.
pub fn set_windows(windows: bool) {
    WINDOWS.set(windows);
}

/// What `f` gives when commands are written for the shells of Windows: for a test on any system.
pub fn as_on_windows<T>(f: impl FnOnce() -> T) -> T {
    struct Back(bool);
    impl Drop for Back {
        fn drop(&mut self) {
            WINDOWS.set(self.0);
        }
    }
    let _back = Back(WINDOWS.replace(true));
    f()
}

/// The arguments tyr was started with, its own name first, without [`VERBATIM`] on Windows.
pub fn arguments() -> Vec<std::ffi::OsString> {
    (std::env::args_os())
        .filter(|a| !cfg!(windows) || a != VERBATIM)
        .collect()
}

/// A word of a command, several, or a whole command, written for the shells of this computer; or
/// that no form holds one of its texts, so that there is no command to show.
///
/// It can't be written by `format!`: [`words!`](crate::words) puts words together, and
/// [`hint!`](crate::hint) says something else in a command's place where there is none.
/// In JSON it is the text, or `null`.
#[derive(
    Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[must_use]
pub struct Word(Option<String>);

/// Why there is no command, as a sentence: for a place that goes on with what to do instead.
pub const WHY_NO_COMMAND: &str = "No command is shown: a name or text in it has a line break, or \"|\" or \"&&\" after a curly quote, which PowerShell or cmd.exe would take for the start of another command.";

/// [`WHY_NO_COMMAND`], with what to do instead.
pub const NO_COMMAND: &str = "No command is shown: a name or text in it has a line break, or \"|\" or \"&&\" after a curly quote, which PowerShell or cmd.exe would take for the start of another command. Use the terminal UI or the web UI for it.";

/// What [`hint!`](crate::hint) writes for a command in backticks that there is none of: it stands
/// wherever the command would in a sentence.
pub const NOT_SHOWN: &str = "a command that is not shown (a name or text in it has a line break, or \"|\" or \"&&\" after a curly quote, which PowerShell or cmd.exe would take for the start of another command; the terminal UI and the web UI need none)";

/// A text in tyr's own code, never one that a user wrote.
impl From<&'static str> for Word {
    fn from(text: &'static str) -> Word {
        Word::plain(text)
    }
}

/// For a test: no command is equal to no text.
impl PartialEq<&str> for Word {
    fn eq(&self, text: &&str) -> bool {
        self.text() == Some(text)
    }
}

impl PartialEq<String> for Word {
    fn eq(&self, text: &String) -> bool {
        self.text() == Some(text)
    }
}

/// No words.
impl Default for Word {
    fn default() -> Word {
        Word::plain("")
    }
}

impl Word {
    /// What tyr itself writes in a command, such as a flag's name: as it is.
    pub fn plain(text: impl Into<String>) -> Word {
        Word(Some(text.into()))
    }

    /// The text to paste, if there is one.
    pub fn text(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// The text to paste, or [`NO_COMMAND`]: for a command that stands by itself, and that
    /// nothing copies.
    pub fn or_why(&self) -> String {
        self.text().unwrap_or(NO_COMMAND).to_string()
    }

    /// `words` with a space between each two.
    pub fn all<'a>(words: impl IntoIterator<Item = &'a Word>) -> Word {
        let all: Option<Vec<&str>> = words.into_iter().map(Word::text).collect();
        Word(all.map(|all| all.join(" ")))
    }
}

/// An argument of [`words!`](crate::words) and [`hint!`](crate::hint).
#[doc(hidden)]
pub trait Part {
    fn write(&self, f: &mut Formatter<'_>, text: &Text) -> std::fmt::Result;
}

impl<T: Display + ?Sized> Part for T {
    fn write(&self, f: &mut Formatter<'_>, _: &Text) -> std::fmt::Result {
        self.fmt(f)
    }
}

impl Part for Word {
    fn write(&self, f: &mut Formatter<'_>, text: &Text) -> std::fmt::Result {
        let Some(word) = &self.0 else {
            text.none.set(true);
            return Ok(());
        };
        text.in_word.set(true);
        let done = f.write_str(word);
        text.in_word.set(false);
        done
    }
}

impl Part for &Word {
    fn write(&self, f: &mut Formatter<'_>, text: &Text) -> std::fmt::Result {
        (**self).write(f, text)
    }
}

#[doc(hidden)]
pub struct Shown<'a>(pub &'a dyn Part, pub &'a Text);

impl Display for Shown<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.0.write(f, self.1)
    }
}

/// What is known of the text that a macro is writing: beside it, since a word may hold any
/// character.
#[doc(hidden)]
#[derive(Default)]
pub struct Text {
    /// A [`Word`] is being written.
    in_word: Cell<bool>,
    /// A word was none, in the command being written.
    none: Cell<bool>,
}

impl Text {
    pub fn words(&self, parts: Arguments<'_>) -> Word {
        let text = parts.to_string();
        Word((!self.none.get()).then_some(text))
    }

    pub fn hint(&self, parts: Arguments<'_>) -> String {
        let mut out = Hint {
            text: self,
            out: String::new(),
            begin: None,
        };
        // A string takes everything; what fails to be shown fails so with `format!` too.
        out.write_fmt(parts).expect("a part that can be shown");
        debug_assert!(!self.none.get(), "a word outside backticks: {}", out.out);
        if self.none.get() {
            out.not_shown();
        }
        out.out
    }
}

struct Hint<'a> {
    text: &'a Text,
    out: String,
    /// Where the last backtick that is no word's stands in `out`.
    begin: Option<usize>,
}

impl Hint<'_> {
    /// The command begun last is taken out.
    fn not_shown(&mut self) {
        self.out.truncate(self.begin.take().unwrap_or(0));
        self.out.push_str(NOT_SHOWN);
        self.text.none.set(false);
    }
}

impl Write for Hint<'_> {
    fn write_str(&mut self, s: &str) -> std::fmt::Result {
        if self.text.in_word.get() {
            self.out.push_str(s);
            return Ok(());
        }
        for part in s.split_inclusive('`') {
            let ends = part.ends_with('`');
            if ends && self.text.none.get() {
                self.not_shown();
                continue;
            }
            self.out.push_str(part);
            if ends {
                self.begin = Some(self.out.len() - 1);
            }
        }
        Ok(())
    }
}

/// `words!("tyr set {} --to {to}", word)`: a [`Word`] of several, none when one of them is none.
#[macro_export]
macro_rules! words {
    ($($args:tt)*) => {
        $crate::shown_parts!(words, $($args)*)
    };
}

/// `hint!("gone (`tyr delete {}`)", word)`: a text with commands in backticks. One that has a
/// [`Word`] that is none is replaced, with its backticks, by [`NOT_SHOWN`](shell::NOT_SHOWN).
#[macro_export]
macro_rules! hint {
    ($($args:tt)*) => {
        $crate::shown_parts!(hint, $($args)*)
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! shown_parts {
    ($what:ident, $text:literal $(, $name:ident = $arg:expr)+ $(,)?) => {{
        let text = $crate::shell::Text::default();
        text.$what(format_args!($text $(, $name = $crate::shell::Shown(&$arg, &text))+))
    }};
    ($what:ident, $text:literal $(, $arg:expr)* $(,)?) => {{
        let text = $crate::shell::Text::default();
        text.$what(format_args!($text $(, $crate::shell::Shown(&$arg, &text))*))
    }};
}

/// `text` as one word of a command: [`windows_word`] on Windows, elsewhere what `posix` makes.
pub fn word(text: &str, posix: impl FnOnce(&str) -> String) -> Word {
    match on_windows() {
        true => windows_word(text),
        false => Word::plain(posix(text)),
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
pub fn joined(flag: &str, value: &str, posix: impl FnOnce(&str) -> String) -> Word {
    if !on_windows() {
        return Word(Some(format!("{flag}={}", posix(value))));
    }
    windows_joined(flag, value)
}

fn windows_joined(flag: &str, value: &str) -> Word {
    match bare(value) && !value.contains(',') {
        true => Word::plain(format!("{flag}={value}")),
        false => windows_quoted(&format!("{flag}={value}")),
    }
}

/// `text` as one word for Windows PowerShell 5.1, PowerShell 7 and `cmd.exe`: as it is; in
/// double quotes; or, where PowerShell would read something in those, after [`VERBATIM`] and with
/// each double quote doubled, which `cmd.exe` and PowerShell then both pass on untouched.
///
/// None for what no form can hold ([`unwritable`]).
pub fn windows_word(text: &str) -> Word {
    // PowerShell reads a `~` or `#` that begins a word, and parts `-a.b` and `-a,b` in two.
    let flag = text.starts_with('-');
    let read = text.starts_with(['~', '#'])
        || (flag && text.contains(','))
        || (flag && !text.starts_with("--") && text.contains(['.', ':']));
    match bare(text) && !read {
        true => Word::plain(text),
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

/// Whether `text` holds what one of the shells would run as another command in every form: a line
/// break, or a `|` or `&&` after an odd number of curly quotes, at which PowerShell takes the
/// quotes for closed, also after [`VERBATIM`].
fn unwritable(text: &str) -> bool {
    let mut odd = false;
    text.char_indices().any(|(at, c)| {
        odd ^= CURLY.contains(&c);
        matches!(c, '\n' | '\r') || (odd && (c == '|' || text[at..].starts_with("&&")))
    })
}

fn windows_quoted(text: &str) -> Word {
    if unwritable(text) {
        return Word(None);
    }
    // PowerShell ends a string at the curly quotes too. An empty word, and one with a `\` at its
    // end, reach a program otherwise from Windows PowerShell 5.1 than from PowerShell 7.
    let verbatim = text.is_empty()
        || text.ends_with('\\')
        || text.contains(['"', '$', '`'])
        || text.contains(CURLY)
        || variable(text);
    if !verbatim {
        return Word(Some(format!("\"{text}\"")));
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
    Word(Some(out))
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
/// or a case of `tyr self-test` expects, which is written once for every system. [`NO_COMMAND`]
/// where there is none.
pub fn command_here(command: &str) -> String {
    match on_windows() {
        true => windows_command(command).or_why(),
        false => command.to_string(),
    }
}

/// `text` with each command in backticks as [`command_here`] gives it, and [`NOT_SHOWN`] for
/// one that is none.
pub fn commands_here(text: &str) -> String {
    match on_windows() {
        true => windows_commands(text),
        false => text.to_string(),
    }
}

fn windows_commands(text: &str) -> String {
    let mut out = String::new();
    for (n, part) in text.split('`').enumerate() {
        let word = (n % 2 == 1 && part.starts_with("tyr ")).then(|| windows_command(part));
        let none = word.as_ref().is_some_and(|w| w.text().is_none());
        // Each part stands between backticks, but for the ends of the text.
        if n > 0 && !(none || out.ends_with(NOT_SHOWN)) {
            out.push('`');
        }
        match &word {
            Some(w) => out.push_str(w.text().unwrap_or(NOT_SHOWN)),
            None => out.push_str(part),
        }
    }
    out
}

/// `command` with each quoted word as [`windows_word`] writes it; one that is written for
/// Windows already is left.
fn windows_command(command: &str) -> Word {
    if command.contains(&format!("{VERBATIM} ")) {
        return Word::plain(command);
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
            Ok([w]) if word.contains(['"', '\'']) => match windows_word(w).text() {
                Some(w) => out.push_str(w),
                None => return Word(None),
            },
            _ => out.push_str(word),
        }
        let spaces = after.len() - after.trim_start_matches(' ').len();
        out.push_str(&after[..spaces]);
        rest = &after[spaces..];
    }
    Word(Some(out))
}

#[cfg(test)]
mod tests;
