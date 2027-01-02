use super::*;

/// The variables of the shells below.
const VARIABLES: [(&str, &str); 4] = [("NAME", "v w"), ("a", "1"), ("x", "2"), ("_", "3")];

/// `line` with each `%NAME%` of [`VARIABLES`] replaced, as `cmd.exe` and PowerShell's `--%` do,
/// in quotes too; any other stays.
fn expanded(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let value = (rest.find('%'))
            .and_then(|end| Some((end, VARIABLES.iter().find(|(n, _)| *n == &rest[..end])?)));
        match value {
            Some((end, (_, v))) => {
                out.push_str(v);
                rest = &rest[end + 1..];
            }
            None => out.push('%'),
        }
    }
    out + rest
}

/// The words a program gets from `line` typed in `cmd.exe`, or why it is another command.
fn cmd(line: &str) -> Result<Vec<String>, String> {
    let line = expanded(line);
    let mut quoted = false;
    for c in line.chars() {
        match c {
            '\n' | '\r' => return Err("a second line".into()),
            '"' => quoted = !quoted,
            '&' | '|' | '<' | '>' | '^' | '(' | ')' if !quoted => return Err(format!("{c}")),
            _ => {}
        }
    }
    Ok(windows_words(&line))
}

fn double(c: char) -> bool {
    matches!(c, '"' | '“' | '”' | '„')
}

/// The same for PowerShell: 7, or Windows PowerShell 5.1 when `old`.
fn powershell(line: &str, old: bool) -> Result<Vec<String>, String> {
    let mut given: Vec<String> = Vec::new();
    let mut rest = line.trim_start();
    while let Some(first) = rest.chars().next() {
        if let Some(raw) = rest.strip_prefix("--% ") {
            let mut quoted = false;
            for (at, c) in raw.char_indices() {
                match c {
                    '\n' | '\r' => return Err("a second line".into()),
                    c if double(c) => quoted = !quoted,
                    '|' if !quoted => return Err("|".into()),
                    '&' if !quoted && raw[at + 1..].starts_with('&') => return Err("&&".into()),
                    _ => {}
                }
            }
            given.push(expanded(raw));
            break;
        }
        let (word, end) = match first {
            '"' => {
                let end = rest[1..].find(double).ok_or("an open quote")? + 1;
                let word = &rest[1..end];
                if word.contains(['$', '`']) {
                    return Err(format!("read in {word}"));
                }
                // What follows would be another argument.
                if rest[end..].chars().nth(1).is_some_and(|c| c != ' ') {
                    return Err(format!("parted after {word}"));
                }
                (word, end + rest[end..].chars().next().unwrap().len_utf8())
            }
            _ => {
                let end = rest.find(' ').unwrap_or(rest.len());
                let word = &rest[..end];
                let one_dash = word.starts_with('-') && !word.starts_with("--");
                if word.contains(|c: char| double(c) || "'`;(){}|&$‘’‚‛".contains(c))
                    || (word.contains(',')
                        && word.split(',').any(|p| !p.starts_with(char::is_alphabetic)))
                    || word.starts_with(['<', '>', '@', '#', '~', '–', '—'])
                    || (one_dash && word.contains(['.', ',']))
                {
                    return Err(format!("read: {word}"));
                }
                (word, end)
            }
        };
        rest = rest[end..].trim_start();
        let spaces = word.contains([' ', '\t']);
        given.push(match (old, spaces || word.is_empty()) {
            // 5.1 drops an empty word, and escapes nothing.
            (true, _) if word.is_empty() => continue,
            (true, true) => format!("\"{word}\""),
            (true, false) => word.to_string(),
            (false, true) => {
                let slashes = word.len() - word.trim_end_matches('\\').len();
                format!("\"{word}{}\"", "\\".repeat(slashes))
            }
            (false, false) => word.to_string(),
        });
    }
    Ok(windows_words(&given.join(" ")))
}

/// What is wrong with the command of `words` in one of the shells.
fn misread(line: &str, words: &[&str]) -> Option<String> {
    let all = [
        ("cmd", cmd(line)),
        ("PowerShell 7", powershell(line, false)),
        ("PowerShell 5.1", powershell(line, true)),
    ];
    all.into_iter().find_map(|(shell, got)| {
        (!got.as_ref().is_ok_and(|g| g == words)).then(|| format!("{shell}: {line} gives {got:?}"))
    })
}

/// <tyr-item id="2efa2c27-c185-4cd7-95f2-0cb260749176" type="unittest">
/// A word of a command for Windows is the same word again in `cmd.exe`, Windows PowerShell 5.1
/// and PowerShell 7, as their documentation says they read a line: with spaces, quotes of every
/// kind, `$`, a backtick, `%NAME%`, `&`, `|`, a `\` at its end or before a quote, empty, or
/// beginning with `-`, `@` or `~`; what no form holds is no word; also every word of up to three such characters, beside others.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn windows_shells_read_the_word_written() {
    let check = |w: &str| {
        // tyr takes `--%` out wherever it stands alone.
        if w == VERBATIM {
            return;
        }
        let Some(word) = windows_word(w).0 else {
            assert!(unwritable(w), "{w}");
            return;
        };
        // After a curly quote without its partner a later word with `|` or `&&` is not covered.
        let odd = w.chars().filter(|c| double(*c) && *c != '"').count() % 2 == 1;
        if odd && (w.contains('|') || w.contains("&&")) {
            if let Some(wrong) = misread(&word, &[w]) {
                panic!("{w}: {wrong}");
            }
            return;
        }
        let line = format!("{word} -t {word} end");
        if let Some(wrong) = misread(&line, &[w, "-t", w, "end"]) {
            panic!("{w}: {wrong}");
        }
        let line = format!("{} end", windows_joined("--flag", w).0.unwrap());
        if let Some(wrong) = misread(&line, &[&format!("--flag={w}"), "end"]) {
            panic!("{w}: {wrong}");
        }
    };
    for w in [
        "Cost of $NAME & more",
        "the \"on\" lamp | del",
        "`tyr check` says it's done!",
        "100 %NAME% of %x%a%",
        "“quoted” text",
        r"C:\My reqs\",
        r#"a\"b\\"#,
        "HEAD^",
        "-a.b",
        "@{u}",
        "key in [\"A-1\", \"B 2\"]",
    ] {
        check(w);
    }
    let alphabet = [
        'a', 'x', '_', ' ', '"', '\'', '$', '`', '%', '&', '|', '\\', '-', '@', '~', '^', '“', '.',
        ';', '(', '>', ',', '#', 'é', '1',
    ];
    let mut words = vec![String::new()];
    for _ in 0..4 {
        words.iter().for_each(|w| check(w));
        words = (words.iter())
            .flat_map(|w| alphabet.iter().map(move |c| format!("{w}{c}")))
            .collect();
    }
}

/// <tyr-item id="49aa851f-f2ef-468f-a017-1ac503d82f13" type="unittest">
/// The form for Windows is the plainest that is read right: the word itself, double quotes, or
/// those after `--%` with quotes doubled and a variable's name broken by quotes; what no form
/// holds, a second line or a `|` or `&&` within curly quotes, is no word, and nothing of it is
/// shown.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn windows_words_are_as_plain_as_can_be() {
    for (word, written) in [
        ("SW-1", "SW-1"),
        (r"C:\Users\RUNNER~1\b\", r"C:\Users\RUNNER~1\b\"),
        ("--title", "--title"),
        ("-Cold", "-Cold"),
        ("status=draft", "status=draft"),
        ("asil,rig", "asil,rig"),
        ("a,", "\"a,\""),
        ("-a,b", "\"-a,b\""),
        ("1.0,2", "\"1.0,2\""),
        ("-a.b", "\"-a.b\""),
        ("~", "\"~\""),
        ("It's 50 % & more!", "\"It's 50 % & more!\""),
        ("", "--% \"\""),
        ("the \"on\" lamp", "--% \"the \"\"on\"\" lamp\""),
        ("costs $5", "--% \"costs $5\""),
        ("%PATH%", "--% \"%\"P\"ATH%\""),
        (r"C:\My reqs\", r#"--% "C:\My reqs\\""#),
        ("“a” | b", "--% \"“a” | b\""),
    ] {
        assert_eq!(windows_word(word), written);
    }
    for word in [
        "one\ntwo & three",
        "one\r\ntwo",
        "one\n",
        "“a | b”",
        "“a && b”",
    ] {
        assert_eq!(windows_word(word).text(), None, "{word}");
        assert_eq!(windows_joined("--reason", word).text(), None, "{word}");
    }
    assert_eq!(windows_joined("--reason", "-x"), "--reason=-x");
    assert_eq!(windows_joined("--by", "a,b"), "\"--by=a,b\"");
    assert_eq!(windows_joined("--reason", "a b"), "\"--reason=a b\"");
    assert_eq!(windows_joined("--reason", "$a"), "--% \"--reason=$a\"");
}

/// <tyr-item id="c8f6f81c-f859-44ab-81c2-98262005c7cb" type="unittest">
/// On Linux and macOS every kind of word keeps the form it had: a hint's in double quotes, in
/// single ones where a shell would read it in those, a directory's in double ones with a `\`, a
/// command line's in single ones, and a name that its hint never quoted as it is.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn posix_words_stay_as_they_were() {
    use crate::api::{operands, posix_word};
    for (word, written) in [
        ("SW-1", "SW-1"),
        ("", "\"\""),
        ("a b", "\"a b\""),
        ("it's", "\"it's\""),
        ("a#b", "\"a#b\""),
        ("a\\b", "'a\\b'"),
        ("it's $5", "'it'\\''s $5'"),
    ] {
        assert_eq!(posix_word(word), written);
    }
    assert_eq!(single_quoted("", "-"), "''");
    assert_eq!(single_quoted("a b", "-"), "'a b'");
    assert_eq!(single_quoted("it's", "-"), "'it'\\''s'");
    // A word that begins with `-` is no flag, in any form.
    for word in ["-T-1", "\"-T 1\"", "'-T $'", "--% \"-T $\""] {
        assert_eq!(operands(&[Word::plain(word)]), format!("-- {word}"));
    }
    assert_eq!(operands(&[Word::plain("--% \"$\"")]), "--% \"$\"");
    if !cfg!(windows) {
        assert_eq!(crate::api::name_word("a b"), "\"a b\"");
        assert_eq!(crate::api::flag_word("--to", "-a b"), "--to=\"-a b\"");
    }
}

/// <tyr-item id="c0fad196-90c9-493a-b6e4-e9435449f59e" type="unittest">
/// A command written for a POSIX shell, as a validation case holds it, has on Windows the words
/// tyr writes there, so that one expected report serves every system; the rest of a text and a
/// command already written for Windows stay.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn an_expected_command_serves_windows_too() {
    for (posix, windows) in [
        (
            "tyr doc r.md  --replace '(a b)' --with N…",
            "tyr doc r.md  --replace \"(a b)\" --with N…",
        ),
        ("tyr set A 'it'\\''s' -C d", "tyr set A \"it's\" -C d"),
        ("-q 'a == \"b\"'", "-q --% \"a == \"\"b\"\"\""),
        ("--reason=\"a b\"", "\"--reason=a b\""),
        ("-C \"/x y/\\$b\"", "-C --% \"/x y/$b\""),
    ] {
        assert_eq!(windows_command(posix), windows);
        assert_eq!(windows_command(windows), windows);
    }
}

/// <tyr-item id="d03eb3ec-0813-4f6d-bf15-5ab6db9ee76b" type="unittest">
/// A command with a word that no form holds is none: in a sentence its backticks go too, and
/// why there is none stands there, whatever its other words hold; the other commands of the
/// sentence stay. By itself it is a sentence, in JSON `null`, and an expected report says the
/// same. On Linux and macOS the same word has its command.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn no_command_stands_for_a_word_that_no_form_holds() {
    use crate::api::{command_word, flag_word, point_command};
    let text = "one\ntwo";
    let (key, flag, whole, json) = as_on_windows(|| {
        let whole = crate::words!("tyr set A {}", flag_word("--title", text));
        let json = serde_json::to_string(&whole).unwrap();
        (command_word("a `b` $c"), command_word(text), whole, json)
    });
    assert_eq!((whole.text(), json.as_str()), (None, "null"));
    assert_eq!(whole.or_why(), NO_COMMAND);
    assert_eq!(serde_json::from_str::<Word>(&json).unwrap(), whole);
    assert_eq!(Word::all([&key, &flag]).text(), None);
    for said in [
        crate::hint!(
            "a `x`: `tyr set {} --text {}`, or `tyr check {}`",
            key,
            flag,
            key
        ),
        crate::hint!("a `x`: `{}`, or `tyr check {}`", whole, key),
        crate::hint!(
            "a `x`: `tyr {k} {f} {k}`, or `tyr check {k}`",
            f = flag,
            k = key
        ),
    ] {
        let check = key.text().unwrap();
        assert_eq!(said, format!("a `x`: {NOT_SHOWN}, or `tyr check {check}`"));
    }
    assert!(NO_COMMAND.starts_with(WHY_NO_COMMAND));
    assert!(!NOT_SHOWN.contains('`') && !NO_COMMAND.contains('`'));
    let from = ["A-1".to_string()];
    let point = || point_command(&from, None, "“a|b”");
    assert_eq!(as_on_windows(point).text(), None);
    let expected = "see `tyr set A --text 'one\ntwo'` or `tyr show A`";
    assert_eq!(
        windows_commands(expected),
        format!("see {NOT_SHOWN} or `tyr show A`")
    );
    if !cfg!(windows) {
        assert_eq!(command_word(text), "\"one\ntwo\"");
        assert_eq!(point(), "tyr link A-1 NEW --instead-of \"“a|b”\"");
    }
}

/// <tyr-item id="3b3fd8df-616c-4af1-9002-9b966abe4ecd" type="unittest" runs_on="linux, macos">
/// A name or a path in a hint stands as it is where a POSIX shell takes it so, also with a `~`,
/// `^`, `#` or `=` within it, else in quotes: `sh` hands over the name itself, and runs nothing.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[cfg(unix)]
#[test]
fn a_posix_shell_reads_the_name_written() {
    use crate::api::{name_flag, name_word};
    if on_windows() {
        return;
    }
    let plain = [
        "SW-1",
        "reqs/a.md:12",
        "tyr/p:SW-1",
        "HEAD~1",
        "v1^",
        "HEAD@{1}",
        "status=done",
        "SW-#",
        "a,b",
        "100%",
        "krav/höjd–2.md",
        "“a”",
    ];
    for name in plain {
        assert_eq!(name_word(name), name);
    }
    let quoted = [
        "",
        "my reqs/a.md",
        "R&D.md",
        "a;b",
        "a|b",
        "a>b",
        "(x)",
        "a*",
        "a?",
        "[ab]",
        "$HOME",
        "`id`",
        "$(id)",
        "it's",
        "a \"b\" $c",
        "a\\b",
        "wow!",
        "~",
        "#1",
        "=ls",
        "a=~/b",
        "a:~/b",
        "{a,b}",
        "{1..3}",
        "a\nb",
        "a\tb",
    ];
    for name in quoted {
        assert_ne!(name_word(name), name);
    }
    for name in plain.into_iter().chain(quoted) {
        let (word, flag) = (name_word(name), name_flag("key", name));
        let line = format!(
            "printf '%s|' {} {}",
            word.text().unwrap(),
            flag.text().unwrap()
        );
        // `bash` expands more than another `sh`.
        for shell in ["sh", "bash"] {
            let Ok(out) = std::process::Command::new(shell)
                .args(["-c", &line])
                .output()
            else {
                continue;
            };
            let out = String::from_utf8(out.stdout).unwrap();
            assert_eq!(out, format!("{name}|key={name}|"), "{shell}: {line}");
        }
    }
}
