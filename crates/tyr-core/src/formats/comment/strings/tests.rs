use super::super::{builtin_specs, comments_only};
use super::{SHELL, Spent, nested};

/// Whether a literal of `format` is open at the end of `text`, and what its comments say:
/// the words `yes…` and `no…` in them.
fn read(format: &str, text: &str) -> (bool, Vec<String>) {
    let mut specs = builtin_specs().into_iter();
    let spec = specs.find(|s| s.name == format).unwrap();
    let (comments, open) = comments_only(&spec, text);
    let words = comments.split(|c: char| !c.is_ascii_alphanumeric());
    let words = words.filter(|w| w.starts_with("yes") || w.starts_with("no"));
    (open.is_some(), words.map(str::to_string).collect())
}

/// Each text is read with LF and CRLF: closed, every `yes` in it in a comment and no `no`.
fn reads(format: &str, texts: &[&str]) {
    for text in texts {
        for nl in ["\n", "\r\n"] {
            let text = text.replace('\n', nl);
            let want = text.matches("yes").count();
            assert!(want > 0, "{text}");
            let (open, words) = read(format, &text);
            assert!(!open, "open: {text}");
            assert_eq!(words, vec!["yes"; want], "{text}");
        }
    }
}

/// <tyr-item id="3c9d5a17-8e42-4f6b-a1d0-6b7e2f4c8a95" type="unittest">
/// Shell quotes are read as a shell reads them: a backslash outside quotes, `$'…'`, quotes in the
/// commands and values of a string, comments and here-documents in these, here-document words
/// quoted in any way and several on a line. The comment after each is read, a `#` in a string,
/// a value (`$#`, `${#a}`) or a here-document is none, and a shift is no here-document.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn shell_strings() {
    reads(
        "shell",
        &[
            "echo it\\'s\n# yes\n",
            "echo \\\" a\\ b \\# no\n# yes\n",
            "x=$'it\\'s'\n# yes\n",
            "x=\"$(echo \"it's\")\" # yes\n# yes\n",
            "x=\"${x:-\"it's\"}\"\n# yes\n",
            "x=\"${x:-it's}\"\n# yes\n",
            "x=\"${x//\\\"/}${y//'\"'/}\"\n# yes\n",
            "x=\"$(sed 's/\"//g' f)\"\n# yes\n",
            "x=\"$(awk '{print \"it'\\''s\"}')\"\n# yes\n",
            "x=\"`echo \"it's\"`\"\n# yes\n",
            "x=\"$(\n  # no: it's a \" and a )\n  ls (a) # no '\n)\"\n# yes\n",
            "x=\"$(cat <<EOF\nit's ) \" # no\nEOF\n)\"\n# yes\n",
            "case $x in\n  \\'*) y ;; # yes\n  \\\"*) z ;; # yes\nesac\n",
            "cat <<\"A B\"\nit's # no\nA B\n# yes\n",
            "cat <<A-B\nit's\n # no\nA-B\n# yes\n",
            "cat <<\\EOF\nit's\n # no\nEOF\n# yes\n",
            "cat <<E'O'F | grep \"<<X\" # it's\nit's\n # no\nEOF\n# yes\n",
            "cat <<A - <<-'B' <<<x\nit's\nB\nA\n # no\n\tB\n# yes\n",
            "echo $# ${#a} \"$#\" $((1 << 2)) $((a << b)) # yes\n# yes\n",
            "cat <<< \"it's\" # yes\n# yes\n",
            "a='x\n# no\n' b=\"y\n# no\n\"\n# yes\n",
            "k=\"$(trim ${l%% #*})\"\nx=\"`f ${l## #}`\" # yes\necho \"go\" # yes\n",
            "\\cp -f a b # yes\n\\. \"$D/x\" # yes\n",
            "echo \"a \\\" $x $ ( { \" # yes\n",
            "echo \\\\ # yes\necho \"\\\\\" # yes\n",
        ],
    );
}

/// <tyr-item id="0e5b8d24-71c6-4a3f-9d82-c4f1a6b37e08" type="unittest">
/// The code in a JavaScript or TypeScript template is followed, with its strings, comments,
/// regular expressions and templates, and the comments after it are read. A Kotlin raw string has
/// no escapes and may end in more quotes than three; Kotlin's other strings have escapes.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn script_and_kotlin_strings() {
    let templates = [
        "x = `a ${b(`c // no`)} // no`; // yes\n",
        "x = `${a ? \"`\" : '}'} it's // no`;\n/* yes */\n",
        "x = `${{a: {b: 1}}.a.b} ' // no`;\n// yes\n",
        "x = `${ /* } ` no */ a // no ` }\n} // no`;\n// yes\n",
        "x = `'${s.replace(/'/g, \"\\\\'\")}' // no`;\n// yes\n",
        "x = `${s.split(/[/`}]/).map(l => /\\/`/.test(l))} no`;\n// yes\n",
        "x = `\\` \\${ // no`; // yes\n",
        "x = `$ { a / b } ${a / b} ${c}/`; // yes\n",
        "const S = styled.a`\n  color: ${({t}) => t.x};\n  // no\n`;\n// yes\n",
        "x = ``; // yes\nit('a', () => { // yes\n",
    ];
    reads("js", &templates);
    reads("ts", &templates);
    reads(
        "kotlin",
        &[
            "val a = \"\"\"C:\\\"\"\" // yes\n// yes\n",
            "val a = \"\"\"\\d // no\n \"a\"\"\"\" // yes\n",
            "val a = \"\"\"\"\"\"; val b = \"\\\"\" // yes\n",
            "val a = '\"' // yes\n/* /* yes */ yes */\n",
            "val a = \"\"\"\n  | it's ${b.c(\"d\")} // no\n\"\"\".trimMargin() // yes\n",
        ],
    );
}

/// <tyr-item id="a17f3e60-2b9c-4d58-8e06-5d3c9b1f7a42" type="unittest">
/// A literal that does not close, or holds more than 16 others within each other, is read by the
/// plain rule of its quote, so that a comment after it is still read; 16 are followed.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn what_does_not_close_is_read_plainly() {
    reads(
        "shell",
        &[
            "x=\"$(a\" # yes\n# yes\n",
            "x=\"${a\" # yes\n",
            "x=\"`a\" # yes\n",
            "cat <<EOF # yes\n# yes\n",
        ],
    );
    reads(
        "js",
        &[
            "x = `${a`; // yes\n// yes\n",
            "x = `${'a`; // yes\n// yes\n",
        ],
    );
    let whole = |n: usize| {
        let text = format!("{}{}", "\"$(".repeat(n), ")\"".repeat(n));
        let end = nested(text.as_bytes(), 1, &SHELL, &mut Spent::default());
        end == Some(text.len())
    };
    assert!(whole(8) && !whole(9));
}

/// <tyr-item id="f2c8b6d9-4a05-4e7c-b3f1-9e6d0a8c5b73" type="unittest">
/// Files of openers that nothing closes are read in linear time, by steps.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn unclosed_openers_stay_linear() {
    for (format, opener) in [
        ("shell", "\"$("),
        ("shell", "\"$( a\" b "),
        ("shell", "\"${a \"b\" c\" "),
        ("js", "`${a` "),
        ("js", "`${ {} /a "),
        ("csharp", "@\"a\"\"b "),
        ("csharp", "\"\"\"\" \"\"\" "),
        ("lua", "[=[a "),
        ("sql", "AS $a$ $b$ "),
        ("sql", ";$$a$$"),
        ("sql", "/**/ $$ $$"),
        ("csharp", "$@\"{a"),
        ("csharp", "$@\"\" {{ {\"a"),
        ("csharp", "@$"),
        ("js", "`${ ,/[a"),
    ] {
        let of = |n: usize| opener.repeat(n);
        let (small, large) = (of(500), of(8000));
        let growth = crate::growth::growth(
            500,
            || drop(read(format, &small)),
            || drop(read(format, &large)),
        );
        assert!(
            growth.ratio() < crate::growth::LIMIT,
            "{format} {opener}: {growth}"
        );
    }
}

/// <tyr-item id="2b8e4f71-6d03-4c9a-85b2-f07c1e9d3a64" type="unittest">
/// Long strings with a word or tag of their own each, none closed or one within the other, are read
/// in linear time too, by steps: here-documents on one line, bodies of SQL within each other.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn openers_that_all_differ_stay_linear() {
    let many = |n: usize, f: &dyn Fn(usize) -> String| (0..n).map(f).collect::<String>();
    let words = |n: usize| many(n, &|k| format!("cat <<w{k:05} "));
    let bodies = |n: usize| {
        many(n, &|k| format!("as $a{k:05}$ ")) + &many(n, &|k| format!("$a{:05}$ ", n - 1 - k))
    };
    let of = |format: &str, text: &dyn Fn(usize) -> String| {
        let (small, large) = (text(500), text(8000));
        crate::growth::growth(
            500,
            || drop(read(format, &small)),
            || drop(read(format, &large)),
        )
    };
    for (format, growth) in [("shell", of("shell", &words)), ("sql", of("sql", &bodies))] {
        assert!(growth.ratio() < crate::growth::LIMIT, "{format}: {growth}");
    }
}

/// <tyr-item id="7d4a9c02-e5b8-4f31-8c67-2a0f9b6e1d58" type="unittest">
/// The strings of C# (`@"…"`, as many quotes as opened it), Lua (`[[…]]`, `[=[…]=]`) and SQL
/// (`$tag$…$tag$`) are skipped whole, and the comments after them read. What only looks like one
/// is code: an index, a parameter, a tag without its end, Oracle's `$$PLSQL_UNIT`; so is a `{…}` of
/// C#'s `$@"…"`, with its strings. The body of a function (also below a comment), of a `DO`
/// block or of `EXECUTE IMMEDIATE` in SQL is code, and its comments are read, unless a quote in it stays open.
/// <tyr-link type="verifies" target="987ccdba-1c4d-4dc8-a183-51b9bbe9833f"></tyr-link>
/// </tyr-item>
#[test]
fn csharp_lua_and_sql_strings() {
    reads(
        "csharp",
        &[
            "var a = @\"C:\\\"; // yes\n// yes\n",
            "var a = @\"it's \"\"x\"\"\n// no\n\"; // yes\n",
            "var a = $@\"{b}\n// no \"\"\"; var c = @$\"\\\"; // yes\n",
            "var a = \"\"\"\"\n  \"\"\" // no\n  \"\"\"\"; // yes\n",
            "var a = $$\"\"\"\n  // no {{b}} \"\" \"\"\"; // yes\n",
            "var a = \"\"; var b = \"\\\"\"; @if(a); // yes\n",
            "var a = @\"open; // no\n// yes\n",
            "var a = $@\"{d[\"k\"]}\n// no\n\"; // yes\n// yes\n",
            "var a = @$\"{{ {(b ? \"}\" : @\"\"\"\") + '\"'} \"\" // no {\n\"; // yes\n// yes\n",
        ],
    );
    reads(
        "lua",
        &[
            "a = [[it's\n-- no\n]] -- yes\n-- yes\n",
            "a = [=[ ]] -- no\n ]=] .. [==[ ]=] -- no\n]==] -- yes\n",
            "a = t[b[1]] -- yes\nb = t[ [[-- no]] ] -- yes\n",
            "a = [[open -- yes\n-- yes\n",
            "--[[ yes\nit's yes ]] a = 1 -- yes\n",
        ],
    );
    reads(
        "sql",
        &[
            "SELECT $$it's$$; -- yes\n-- yes\n",
            "SELECT $a$ -- no\n $$ -- no\n $b$ $a$; -- yes\n",
            "SELECT $1, a$b$c, '$$', $2; -- yes\n/* yes */\n",
            "SELECT $$open; -- yes\n",
            "CREATE FUNCTION f() RETURNS int AS $$\nBEGIN\n  -- yes, it's code\n  RETURN 1; -- yes\nEND\n$$ LANGUAGE plpgsql; -- yes\nCREATE FUNCTION g() AS $$ -- yes\n$$;\n-- yes\n",
            "CREATE FUNCTION f() AS $f$\n  x := $q$it's -- no\n$q$; -- yes\n$f$; -- yes\n",
            "do language plpgsql $$ BEGIN /* yes */ END $$; DO $x$ DO $y$ -- yes\n $y$ $x$; -- yes\n",
            "DELIMITER $$\nCREATE PROCEDURE f() BEGIN\n  -- yes\n  /* yes */ SELECT 'a';\nEND$$\nCALL f() $$ -- yes\nDELIMITER ;\n-- yes\n",
            "CREATE FUNCTION f() AS -- yes, the body\n -- yes\n$$ -- yes\n$$;\nDO/* yes */$$ -- yes\n$$;\n-- yes\n",
            "SELECT 1 -- yes as\n, $$ -- no\n$$; -- yes\n",
            "EXECUTE IMMEDIATE $$\nBEGIN\n  -- yes\nEND; $$; -- yes\n",
            "f($$PLSQL_UNIT, $$plsql_line); -- yes\ng($$PLSQL_UNIT); SELECT $$plsql_x$$; -- yes\n",
            "DO $$ -- yes\n x := E'it\\'s -- no'; -- yes\n$$; SELECT e'\\'', name'a' -- yes\n",
            "COMMENT ON x IS 'a'; CREATE FUNCTION f() AS $$ x = it's -- no\n$$ LANGUAGE x; -- yes\n",
        ],
    );
}
