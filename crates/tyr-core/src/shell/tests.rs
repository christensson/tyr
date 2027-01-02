use super::*;

/// The variables of the shells below.
const VARIABLES: [(&str, &str); 4] = [("NAME", "v w"), ("a", "1"), ("x", "2"), ("_", "3")];

/// `line` with each `%NAME%` of [`VARIABLES`] replaced, as `cmd.exe` does and PowerShell after its `--%`,
/// in quotes too; any other stays.
fn expanded(line: &str) -> String {
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let value = rest.find('%').and_then(|end| {
            // `%NAME:a=b%` has each `a` in the value replaced; which matters not.
            let (name, change) = rest[..end].split_once(':').unwrap_or((&rest[..end], "="));
            let (_, v) = VARIABLES.iter().find(|(n, _)| *n == name)?;
            change.contains(['=', '~']).then_some((end, v))
        });
        match value {
            Some((end, v)) => {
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

/// Whether PowerShell makes an array, a comment, a parameter or two words of one whose part outside
/// quotes is `bare`, and which has `quotes` beside it.
fn read_bare(bare: &str, quotes: bool) -> bool {
    let one_dash = bare.starts_with('-') && !bare.starts_with("--");
    let parts = |bare: &str| bare.split(',').any(|p| !p.starts_with(char::is_alphabetic));
    bare.starts_with(['<', '>', '@', '#', '~', '–', '—'])
        || (bare.contains(',') && (quotes || parts(bare)))
        || (one_dash && (quotes || bare.contains(['.', ','])))
        || (quotes && bare.starts_with(['.', '\\', '+', '*', '^', '!', '[', '=', ':']))
}

/// One argument at the start of `line` as PowerShell reads it, and where it ends. A word that
/// begins with a quote ends with it; in any other, quoted parts are parts of the word.
fn argument(line: &str) -> Result<(String, usize), String> {
    let mut word = String::new();
    let mut bare = String::new();
    let mut quoted = false;
    let begins = line.starts_with(double);
    let mut end = 0;
    let mut chars = line.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let next = chars.peek().map(|(_, n)| *n);
        match c {
            ' ' if !quoted => break,
            c if double(c) => {
                if quoted && next.is_some_and(double) {
                    // Two are one of the text.
                    chars.next();
                    word.push(c);
                    continue;
                }
                quoted = !quoted;
                end = at + c.len_utf8();
                if !quoted && begins && next.is_some_and(|n| n != ' ') {
                    return Err(format!("parted after {word}"));
                }
                continue;
            }
            '`' => return Err(format!("read in {line}")),
            // A variable, or what `$(…)` gives.
            '$' if next.is_some_and(|n| n.is_alphanumeric() || "_$?^:{".contains(n))
                || (next == Some('(')) =>
            {
                return Err(format!("read in {line}"));
            }
            c if !quoted && "'`;(){}|&‘’‚‛".contains(c) => {
                return Err(format!("read: {line}"));
            }
            _ => {}
        }
        word.push(c);
        end = at + c.len_utf8();
        if !quoted {
            bare.push(c);
        }
    }
    if quoted {
        return Err("an open quote".into());
    }
    if !begins && read_bare(&bare, line[..end].contains(double)) {
        return Err(format!("read: {line}"));
    }
    Ok((word, end))
}

/// The same for PowerShell: 7.3 and later, or Windows PowerShell 5.1 when `old`.
fn powershell(line: &str, old: bool) -> Result<Vec<String>, String> {
    let mut given: Vec<String> = Vec::new();
    let mut rest = line.trim_start();
    while !rest.is_empty() {
        if let Some(raw) = rest.strip_prefix("--% ") {
            let raw = expanded(raw);
            match old {
                true => given.push(raw),
                // It builds a list, each piece as it stands, its quotes too.
                false => given.extend(raw.split(' ').filter(|w| !w.is_empty()).map(String::from)),
            }
            break;
        }
        let (word, end) = argument(rest)?;
        if word == "--%" {
            return Err("taken for the sign, in quotes too".into());
        }
        rest = rest[end..].trim_start();
        match old {
            false => given.push(word),
            // 5.1 drops an empty word, and escapes nothing.
            true if word.is_empty() => {}
            true if word.contains(char::is_whitespace) => given.push(format!("\"{word}\"")),
            true => given.push(word),
        }
    }
    match old {
        true => Ok(windows_words(&given.join(" "))),
        false => Ok(given),
    }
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
/// and PowerShell 7, as their documentation and source say they read a line: with spaces, `$`,
/// `%NAME%`, `&`, `|`, a `\` at its end or before a `$`, or beginning with `-`, `@` or `~`; by
/// itself, behind `--flag=` and as the value of a flag, where an empty one is held too; every word of
/// up to three such characters, beside others. Without a form are only those that hold a line break,
/// a double or curly quote, a backtick or `$$`, end in `\` with a space, or need a part outside the
/// quotes and begin with a sign that can't stand there. What `--%` hands over, PowerShell 7 parts.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn windows_shells_read_the_word_written() {
    // What no form holds, also behind `--flag=`.
    let never = |w: &str| {
        w.contains(['\n', '"', '“', '`'])
            || w.contains("$$")
            || (w.ends_with('\\') && w.contains(' '))
    };
    let check = |w: &str| {
        let flag = windows_joined("--flag", w).0;
        assert_eq!(flag.is_none(), never(w), "{w}");
        if let Some(flag) = &flag {
            let line = format!("{flag} end");
            if let Some(wrong) = misread(&line, &[&format!("--flag={w}"), "end"]) {
                panic!("{w}: {wrong}");
            }
        }
        let value = as_on_windows(|| option("--flag", w, str::to_string)).0;
        let Some(word) = windows_word(w).0 else {
            assert_eq!(value, flag, "{w}");
            let begins = w.starts_with(|c: char| c.is_alphanumeric() || "_$%/".contains(c));
            let parts = w.contains(['$', '%', '\\']) && !begins;
            assert!(never(w) || w.is_empty() || w == "--%" || parts, "{w}");
            return;
        };
        assert_eq!(value.unwrap(), format!("--flag {word}"));
        // A `%` here ends no variable begun there.
        let line = format!("{word} \"a=b 5 %\"");
        if let Some(wrong) = misread(&line, &[w, "a=b 5 %"]) {
            panic!("{w}: {wrong}");
        }
        let line = format!("{word} -t {word} end");
        if let Some(wrong) = misread(&line, &[w, "-t", w, "end"]) {
            panic!("{w}: {wrong}");
        }
    };
    for w in [
        "Cost of $NAME & more",
        "the \"on\" lamp | del",
        "$(del x) costs $5 | $HOME",
        r"C:\My $reqs\x\",
        r"C:\$a\%b%\",
        r"a\\$b\\",
        "“a | b”",
        "one\ntwo",
        "`tyr check` says it's done!",
        "100 %NAME% of %x%a%",
        "“quoted” text",
        r"C:\My reqs\",
        r#"a\"b\\"#,
        "HEAD^",
        "at %x: y",
        "(my%20file%20name.md)",
        "-a.b",
        "--%",
        "@{u}",
        "key in [\"A-1\", \"B 2\"]",
    ] {
        check(w);
    }
    let alphabet = [
        'a', 'x', '_', ':', ' ', '"', '\'', '$', '`', '%', '&', '|', '\\', '-', '@', '~', '^', '“',
        '.', ';', '(', '>', ',', '#', 'é', '1',
    ];
    let mut words = vec![String::new()];
    for _ in 0..4 {
        words.iter().for_each(|w| check(w));
        words = (words.iter())
            .flat_map(|w| alphabet.iter().map(move |c| format!("{w}{c}")))
            .collect();
    }
    // The form with `--%` that tyr once wrote: right in Windows PowerShell alone.
    let line = "--% \"the \"\"on\"\" lamp\"";
    assert_eq!(powershell(line, true).unwrap(), ["the \"on\" lamp"]);
    let parted = ["\"the", "\"\"on\"\"", "lamp\""];
    assert_eq!(powershell(line, false).unwrap(), parted);
    assert!(misread(line, &["the \"on\" lamp"]).is_some());
}

/// <tyr-item id="49aa851f-f2ef-468f-a017-1ac503d82f13" type="unittest">
/// The form for Windows is the plainest that is read right: the word itself, double quotes, or
/// those with a `$`, the first `%` of a variable's name and a `\` at the end outside them, after the
/// name of a flag or field or the first letters; an empty value stands behind `=`. What no form
/// holds, such as a quote or a second line, is no word, and nothing of it is shown.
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
        ("costs $5", "costs\" \"$\"5\""),
        ("costs 5 $", "\"costs 5 $\""),
        ("$(x) y", "$\"(x) y\""),
        ("title=costs $5", "title=\"costs \"$\"5\""),
        ("--title=(a) $5", "--title=\"(a) \"$\"5\""),
        ("%PATH%", "%\"PATH%\""),
        ("100 %PATH% of", "100\" \"%\"PATH% of\""),
        (r"C:\R&D\", r#"C":\R&D"\"#),
        (r"C:\$a", r#"C":"\$"a""#),
    ] {
        assert_eq!(windows_word(word), written);
    }
    for word in [
        "one\ntwo & three",
        "one\r\ntwo",
        "one\n",
        "the \"on\" lamp",
        "a `b`",
        "“a” b",
        "a $$ b",
        r"C:\My reqs\",
    ] {
        assert_eq!(windows_word(word).text(), None, "{word}");
        assert_eq!(windows_joined("--reason", word).text(), None, "{word}");
    }
    for (word, written) in [("", "--text="), ("(a) $5", "--text=\"(a) \"$\"5\"")] {
        assert_eq!(windows_word(word).text(), None);
        assert_eq!(
            as_on_windows(|| crate::api::option_word("--text", word)),
            written
        );
        assert_eq!(
            as_on_windows(|| crate::api::option_word("-t", word)).text(),
            None
        );
    }
    assert_eq!(windows_joined("--reason", "-x"), "--reason=-x");
    assert_eq!(windows_joined("--by", "a,b"), "\"--by=a,b\"");
    assert_eq!(windows_joined("--reason", "a b"), "\"--reason=a b\"");
    assert_eq!(windows_joined("--reason", "$a"), "--reason=$\"a\"");
}

/// <tyr-item id="15f0e5a5-8b16-4b4d-b504-2f9a1229436c" type="unittest">
/// A query in a command for Windows has its strings in single quotes, which find the same; one that
/// this could change, with a quote in a string or a comment, is left as it is, and has no command. On
/// Linux and macOS every query stays.
/// <tyr-link type="verifies" target="37d8910d-9ae9-4fc1-b9e0-75d774e01d4f"></tyr-link>
/// </tyr-item>
#[test]
fn a_query_for_windows_has_single_quotes() {
    use crate::api::query_word;
    for (text, written) in [
        ("key in [\"A-1\", 'B']", "key in ['A-1', 'B']"),
        ("title.matches(\"a\\\\.b$\")", "title.matches('a\\\\.b$')"),
        ("asil == QM", "asil == QM"),
    ] {
        assert_eq!(windows_query(text).as_deref(), Some(written));
        let word = as_on_windows(|| query_word(text));
        assert_eq!(word, format!("--query \"{written}\""));
    }
    for text in [
        "title == \"it's\"",
        "title == 'the \"on\" lamp'",
        "title == \"a\\\"b\"",
        "title == \"a\\\\\"",
        "title == \"\"\"a\"\"\"",
        "a // \"b\"",
        "title == \"a",
    ] {
        assert_eq!(windows_query(text), None, "{text}");
        assert_eq!(as_on_windows(|| query_word(text)).text(), None, "{text}");
    }
    let short = as_on_windows(|| option("-q", "(a == '$x')", str::to_string));
    assert_eq!(short, "--query=\"(a == '\"$\"x')\"");
    if !cfg!(windows) {
        assert_eq!(query_word("a == \"b\""), "--query 'a == \"b\"'");
    }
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
    for word in ["-T-1", "\"-T 1\"", "'-T $'"] {
        assert_eq!(operands(&[Word::plain(word)]), format!("-- {word}"));
    }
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
        ("-q 'a == \"b\"'", "-q \"a == 'b'\""),
        ("--reason=\"a b\"", "\"--reason=a b\""),
        ("--text '' -C d", "--text= -C d"),
        (
            "--replace '(my%20file%20b.md)'",
            "--replace=\"(my\"%\"20file%20b.md)\"",
        ),
        ("--query='a == \"b\"'", "\"--query=a == 'b'\""),
        (
            "tyr list -q '(a == \"$x\")'",
            "tyr list --query=\"(a == '\"$\"x')\"",
        ),
        ("set A 'title=costs $5'", "set A title=\"costs \"$\"5\""),
        ("--text '(a) $5'", "--text=\"(a) \"$\"5\""),
        ("-C \"/x y/\\$b\"", "-C /\"x y/\"$\"b\""),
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
        (command_word("a (b) $c"), command_word(text), whole, json)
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
