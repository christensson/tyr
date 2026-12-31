use super::*;
use crate::model::Model;
use crate::scan::{FileScan, scan_text};

const ID: &str = "aaaaaaaa-0000-4000-8000-000000000001";

fn scan(name: &str, text: &str) -> FileScan {
    let yaml = "items:\n  - name: req\n";
    let model = Model::from_str(yaml, "/p".as_ref(), "/p/tyr-model.yaml".as_ref());
    let path = std::path::Path::new("/p").join(name);
    scan_text(&model.unwrap(), &path, name, text).unwrap()
}

/// <tyr-item id="b9e61f27-0d4c-4b8a-97a3-5c2e8d7f1046" type="unittest">
/// In a language whose strings are read only roughly, an item in comment lines that a string
/// over several lines takes is told at its tag, with the line the string opens on: after a
/// regular expression, in a block comment, in a here-document, several of them, with CR LF; on one
/// line, after code, on the string's own first or last line, without an id, closing itself or its
/// tag over two lines, with another tag between backticks in it. Not told: one read, one without
/// marks before its lines, one with a placeholder for its id, between backticks or without an end,
/// one in a string on one line or that nothing closes, and one in a Python or Rust string.
/// <tyr-link type="verifies" target="8e721373-ecee-409d-b970-4d04673ed49a"></tyr-link>
/// </tyr-item>
#[test]
fn an_item_in_a_string_is_told() {
    let told = |name: &str, text: &str| {
        let fs = scan(name, text);
        (fs.diagnostics.iter())
            .filter(|d| d.code == Code::ItemNotRead)
            .map(|d| (d.line, d.message.contains("opens on line 1.")))
            .collect::<Vec<_>>()
    };
    let item = |mark: &str| {
        format!("{mark} <tyr-item id=\"{ID}\" type=\"req\">\n{mark} A\n{mark} </tyr-item>\n")
    };
    let (js, sh) = (item("//"), item("#"));
    let sql = item("--");
    let id = format!("id=\"{ID}\"");
    let open = format!("<tyr-item {id} type=\"req\">");
    let one = format!("-- <tyr-item {id} type=\"req\">T</tyr-item>\n");
    let block = format!("/** <tyr-item id=\"{ID}\" type=\"req\">\n * A\n * </tyr-item> */\n");
    for (name, text, lines) in [
        ("a.ts", format!("x = /`/;\n{js}y = /`/;\n"), vec![2]),
        ("a.js", format!("x = /`/;\n{js}{js}y = /`/;\n"), vec![2, 5]),
        ("a.ts", format!("x = /`/;\n{block}y = `;\n"), vec![2]),
        ("a.sh", format!("cat <<EOF >a.py\n{sh}EOF\n"), vec![2]),
        (
            "a.sql",
            format!("x 'it\\'s';\n{}y 'z\n';\n", item("--")),
            vec![2],
        ),
        // The quote of the tag itself ends the string; no mark on the lines but `/*`.
        (
            "a.sql",
            format!("x 'it\\'s';\n/*\n{}*/\ny 'z\n';\n", item("")),
            vec![3],
        ),
        ("a.sh", format!("x \"$[ \\\"\n{sh}"), vec![2]),
        ("a.ts", format!("x = `a`;\n{js}y = `b`;\n"), vec![]),
        ("a.ts", format!("x = `\n{}`;\n", item("")), vec![]),
        (
            "a.ts",
            format!("x = `\n{}`;\n", js.replace(ID, "${id}")),
            vec![],
        ),
        (
            "a.ts",
            format!("x = `\n{}`;\n", js.replace("</tyr-item>", "")),
            vec![],
        ),
        (
            "a.ts",
            format!("x = `\n{}`;\n", js.replace("\n// ", " ")),
            vec![2],
        ),
        (
            "a.sql",
            format!("x 'it\\'s';\ny := 1; {sql}z 'z\n';\n"),
            vec![2],
        ),
        ("a.sql", format!("f($$x, y); {one}g($$z);\n"), vec![1]),
        (
            "a.sql",
            format!("f($$x\n -- $$ <{}g($$z);\n", &one[4..]),
            vec![2],
        ),
        (
            "a.sh",
            format!("cat <<EOF {}EOF\n", one.replace("--", "#")),
            vec![1],
        ),
        (
            "a.js",
            format!("x = /'/; {}", one.replace("--", "//")),
            vec![1],
        ),
        (
            "a.js",
            format!("x = /`/;\n/* y `z`\n{}*/ `\n`", &one[3..]),
            vec![3],
        ),
        (
            "a.ts",
            format!("x = `\n{}`;\n", js.replace(&id, "")),
            vec![2],
        ),
        (
            "a.ts",
            format!("x = `\n// <tyr-item {id} type=\"req\"/>\n`;\n"),
            vec![2],
        ),
        (
            "a.ts",
            format!("x = `\n{}`;\n", js.replace(" type", "\n//   type")),
            vec![2],
        ),
        (
            "a.ts",
            format!("x = /`/;\n{}y = /`/;\n", js.replace("A", "A `<tyr-item>`")),
            vec![2],
        ),
        (
            "a.js",
            format!(
                "x = /'/; {}",
                one.replace("--", "//").replace("T<", "it's<")
            ),
            vec![1],
        ),
        (
            "a.js",
            format!(
                "x = ['{}', 'T</tyr-item>'];\n",
                &js[..js.find('\n').unwrap()]
            ),
            vec![],
        ),
        (
            "a.ts",
            format!("x = `\n// \\`<{}`;\n", one[4..].replace('\n', "`\n")),
            vec![],
        ),
        (
            "a.ts",
            "x = `\n// <tyr-item …>\n// </tyr-item>`;\n".into(),
            vec![],
        ),
        (
            "a.sh",
            format!("x='{}'\n", one.trim().replace("--", " #")),
            vec![],
        ),
        (
            "a.kt",
            format!("x = \"\"\"{}\"\"\"\n", one.trim().replace("--", "//")),
            vec![],
        ),
        // An apostrophe in the item's text, and a list of strings.
        (
            "a.js",
            format!("x = /'/; /* {open}Don't\n * A <b>, can't\n * </tyr-item> */\n"),
            vec![1],
        ),
        (
            "a.js",
            format!("x = /'/; // {open}Don't <b>x</b></tyr-item>\n"),
            vec![1],
        ),
        (
            "a.js",
            format!("x = ['// {open}',\n'// A',\n'// </tyr-item>'];\n"),
            vec![],
        ),
        // A path in a string opens no comment for what stands below; Swift's raw strings.
        (
            "a.ts",
            format!("x = `\na/*\n`;\ny = '{open}T</tyr-item>';\n/* */\n"),
            vec![],
        ),
        (
            "a.js",
            format!("x = /'/; /* don't\n * {open}T</tyr-item> */\n"),
            vec![2],
        ),
        (
            "a.js",
            format!("x = 'src/*';\ny = `\n{open}T</tyr-item>`;\n/* */\n"),
            vec![],
        ),
        (
            "a.js",
            format!("x = /'/; // {open}Show '--x' only</tyr-item>\n"),
            vec![1],
        ),
        (
            "a.js",
            format!("a = '// {open}';\nb = \"</tyr-item>\";\n"),
            vec![],
        ),
        (
            "a.ts",
            format!(
                "x = `\n// {} n=\"a tyr-item\">T</tyr-item>`;\n",
                &open[..open.len() - 1]
            ),
            vec![2],
        ),
        (
            "a.cs",
            format!("x = @\"\n// {open}see <tyr-item>\n// </tyr-item>\n"),
            vec![2],
        ),
        (
            "a.swift",
            format!("x = #\"// {open}T</tyr-item>\"#\n"),
            vec![],
        ),
        (
            "a.ts",
            format!(
                "x = /`/;\n// {} n=\"a<b\">T</tyr-item >\ny = /`/;\n",
                &open[..open.len() - 1]
            ),
            vec![2],
        ),
        (
            "a.ts",
            format!(
                "x = /`/;\n/* {}\n\n type=\"req\">T</tyr-item> */\ny = /`/;\n",
                &open[..open.len() - 12]
            ),
            vec![2],
        ),
        (
            "a.ts",
            format!("x = /`/;\n// {open}see <tyr-item>\n// </tyr-item>\ny = /`/;\n"),
            vec![2],
        ),
        (
            "a.ts",
            format!(
                "x = /`/;\n// {}T</tyr-item>\ny = /`/;\n",
                open.replace(ID, "a.b")
            ),
            vec![2],
        ),
        ("a.ts", format!("x = `\n{js}"), vec![]),
        ("a.py", format!("x = \"\"\"\n{sh}\"\"\"\n"), vec![]),
        ("a.rs", format!("let x = \"\n{js}\";\n"), vec![]),
    ] {
        let want: Vec<_> = lines.into_iter().map(|l| (l, true)).collect();
        assert_eq!(told(name, &text), want, "{name}: {text}");
        assert_eq!(
            told(name, &text.replace('\n', "\r\n")),
            want,
            "{name}: {text}"
        );
    }
}

/// <tyr-item id="abebd187-8148-4bca-9ffa-da96f6544728" type="unittest">
/// No item in a comment is lost without a word: files of random pieces, quotes of every kind,
/// here-documents, templates, strings between dollars, comments and code, one in three of them an
/// item (on one line or several, after code, without an id, closing itself, in a block comment).
/// Each is read, or something is said at its tag, or of a string above that never closes. Many are
/// read and many told in each language.
/// <tyr-link type="verifies" target="8e721373-ecee-409d-b970-4d04673ed49a"></tyr-link>
/// </tyr-item>
#[test]
fn every_item_in_a_comment_is_read_or_told() {
    #[rustfmt::skip]
    let languages: [(&str, &str, &[&str]); 7] = [
        ("a.sh", "#", &[
            "x='", "'", "\"", "\\\"", "\\'", "$'", "\"$(", ")\"", "\"${x:-", "}\"", "`", "$(",
            "cat <<A\n", "cat <<'B C' <<-A\n", "\nA\n", "\nB C\n", "((1 << n))", "\nn\n",
            " # it's\n", " # \"x\n", "${#a}", "a b", "\n",
        ]),
        ("a.kt", "//", &["\"", "'", "\"\"\"", "\\", "'\"'", "/*", "*/", "// it's\n", "${", "}", "a b", "\n"]),
        ("a.ts", "//", &[
            "`", "`${", "}`", "${", "}", "/`/", "/'/", "\"", "'", "\\", "{", "/*", "*/", "/* ` */",
            "// it's\n", "a / b", "\n",
        ]),
        ("a.cs", "//", &[
            "@\"", "$@\"", "\"", "\"\"", "\"\"\"", "$$\"\"\"\"", "{", "}", "{d[\"k\"]}", "{{", "'\"'", "'", "\\",
            "/*", "*/", "// it's\n", "a b", "\n",
        ]),
        ("a.swift", "//", &["\"", "\"\"\"", "\\", "\\(", ")", "#\"", "/*", "*/", "// it's\n", "a b", "\n"]),
        ("a.lua", "--", &[
            "[[", "]]", "[=[", "]=]", "--[[", "--[=[", "\"", "'", "\\", "-- it's\n", "a[b[1]]", "\n",
        ]),
        ("a.sql", "--", &[
            "$$", "$a$", "AS $$", "AS -- it's\n$$", "DO /* x */ $$", "EXECUTE IMMEDIATE $$",
            "$$PLSQL_UNIT", "'", "E'", "\\'", "\"", "/*", "*/", "-- it's\n", "a b", "\nDELIMITER $$\n", "\n",
        ]),
    ];
    // A row of numbers that look random, the same each time.
    let mut seed = 1u64;
    let mut next = |n: usize| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) as usize % n
    };
    for (name, mark, pieces) in languages {
        let format = Model::from_str("items:\n  - name: req\n", "/p".as_ref(), "/p/m".as_ref());
        let format = format
            .unwrap()
            .file_type_for(name.as_ref())
            .unwrap()
            .format
            .clone();
        let spec = format.comments().unwrap();
        let (mut read, mut told) = (0, 0);
        for _ in 0..1000 {
            let mut text = String::new();
            let mut tags = Vec::new();
            for _ in 0..3 + next(12) {
                if next(3) > 0 {
                    text += pieces[next(pieces.len())];
                    text += ["", " "][next(2)];
                    continue;
                }
                text += ["\n", "\n", " ", "x = 1; "][next(4)];
                let id = format!("aaaaaaaa-0000-4000-8000-{:012}", tags.len() + 1);
                let block = spec.block.first().filter(|_| next(3) == 0);
                let (open, line, close) = match block {
                    Some(b) => (b.open.as_str(), "", format!(" {}", b.close)),
                    None => (mark, mark, String::new()),
                };
                text += &format!("{open} ");
                let attrs = match next(4) {
                    0 => "type=\"req\"".to_string(),
                    _ => format!("id=\"{id}\" type=\"req\""),
                };
                tags.push(text.len());
                text += &match next(4) {
                    0 => format!("<tyr-item {attrs}/>"),
                    1 => format!("<tyr-item {attrs}>T</tyr-item>"),
                    2 => format!("<tyr-item {attrs}>\n{line} T\n{line} </tyr-item>"),
                    _ => format!(
                        "<tyr-item {}>\n{line} </tyr-item>",
                        attrs.replace("\" ", &format!("\"\n{line} "))
                    ),
                };
                text += &format!("{close}\n");
            }
            let fs = scan(name, &text);
            let index = LineIndex::new(&text);
            for at in tags {
                let (line, col) = index.pos(&text, at);
                let said = fs.diagnostics.iter().find(|d| match d.code {
                    Code::UnclosedCode => (d.line, d.col) <= (line, col),
                    _ => (d.line, d.col) == (line, col),
                });
                let is_read = fs.items.iter().any(|i| (i.line, i.col) == (line, col));
                assert!(
                    is_read || said.is_some(),
                    "{name}, line {line}:\n{text}\n{:?}",
                    fs.diagnostics
                );
                read += usize::from(is_read);
                told += usize::from(said.is_some_and(|d| d.code == Code::ItemNotRead));
            }
        }
        assert!(read > 500 && told > 50, "{name}: {read} read, {told} told");
    }
}

/// <tyr-item id="2e07e259-4065-45f7-a017-6ef540e2eba7" type="unittest">
/// Looking for items in strings takes work that grows with the file: sixteen times as many of
/// them, on lines of their own, all on one line, between backticks, without an end or each in a
/// string of its own, take less than 64 times the steps and allocations.
/// <tyr-link type="verifies" target="8e721373-ecee-409d-b970-4d04673ed49a"></tyr-link>
/// </tyr-item>
#[test]
fn many_items_in_strings_take_linear_time() {
    use crate::growth::{LIMIT, growth};
    let item = format!("<tyr-item id=\"{ID}\" type=\"req\">");
    for (piece, told) in [
        (format!("// {item}T</tyr-item>\n"), true),
        (format!("/* {item}T</tyr-item> */ "), true),
        (format!("// \\`{item}T</tyr-item> "), true),
        (format!("// {item}\n"), false),
        (format!(" /*\n`;\ny = '{item}';\nx = `\n"), false),
        (format!("`;\ny = '// {item}'; x = `\n"), false),
        (format!("`;\nx = `\n// {item}T</tyr-item>\n"), true),
        ("<tyr-item ".to_string(), false),
    ] {
        let run = |n: usize| {
            let text = format!("x = `\n{}\n`;\n", piece.repeat(n));
            let fs = scan("a.ts", &text);
            let n = fs.diagnostics.len();
            assert_eq!(n > 1, told, "{piece}: {:?}", fs.diagnostics);
        };
        let g = growth(50, || run(50), || run(800));
        assert!(g.ratio() < LIMIT, "{piece}: {g}");
    }
}
