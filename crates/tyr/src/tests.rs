//! The tests of `main.rs`.

use super::{command_elsewhere, ends_by_itself, operation, writes};
use clap::CommandFactory;
use tyr_core::shell::command_here;

/// <tyr-item id="248b3d40-409f-40e9-98d0-927ea28e93d7" type="unittest">
/// The command a refusal names in an external's own directory is the one given, without
/// `--project` and `-C`, its words quoted for a shell where they need it.
/// <tyr-link type="verifies" target="b78d0fa4-5bf4-4bb5-b475-0cff43992c9e"></tyr-link>
/// </tyr-item>
#[test]
fn the_command_is_named_again_without_project_and_dir() {
    let args = |a: &[&str]| a.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    assert_eq!(
        command_elsewhere(&args(&[
            "--project",
            "x",
            "set",
            "A-1",
            "--title",
            "It's new"
        ])),
        command_here("set A-1 --title 'It'\\''s new'")
    );
    assert_eq!(
        command_elsewhere(&args(&["-C", "d", "tui", "--project=x", "-f", "key=K-#"])),
        command_here("tui -f 'key=K-#'")
    );
    assert_eq!(
        command_elsewhere(&args(&["list", "--", "a b"])),
        command_here("list -- 'a b'")
    );
    // A value that looks like `-CDIR` is kept.
    assert_eq!(
        command_elsewhere(&args(&["set", "A", "--title", "-Cold"])),
        "set A --title -Cold"
    );
}

/// <tyr-item id="808d7e28-c7b4-4360-b069-ecbe7b41c0ef" type="unittest">
/// Every command is under exactly one heading of the top-level help, and every summary
/// is one line of at most 60 characters starting with a capital letter.
/// <tyr-link type="verifies" target="2b561d14-1045-41c3-aadb-3d9b2f11f3ee"></tyr-link>
/// </tyr-item>
#[test]
fn commands_grouped_and_short() {
    let cmd = crate::cli::Cli::command();
    let grouped: Vec<&str> = crate::cli::GROUPS
        .iter()
        .flat_map(|(_, names)| names.iter().copied())
        .collect();
    for sub in cmd.get_subcommands() {
        let name = sub.get_name();
        let n = grouped.iter().filter(|g| **g == name).count();
        assert_eq!(n, 1, "`{name}` is under {n} headings");
        let about = sub.get_about().map(|a| a.to_string()).unwrap_or_default();
        assert!(!about.is_empty() && about.len() <= 60, "{name}: '{about}'");
        assert!(!about.contains('\n'), "{name}: one line");
        assert!(
            about.chars().next().unwrap().is_uppercase(),
            "{name}: '{about}'"
        );
    }
    // Only clap's own help command is grouped without being one of ours.
    for g in grouped {
        assert!(g == "help" || cmd.find_subcommand(g).is_some(), "{g}");
    }
}

/// <tyr-item id="535a27b1-cdff-41e9-96a5-a0f31ce86746" type="unittest">
/// `tyr --version` names the build commit's first 12 digits after the version when
/// the binary has one (hex digits only), and only the version otherwise.
/// <tyr-link type="verifies" target="c1131a4c-4f89-4ee5-9c49-a23dc41875f0"></tyr-link>
/// </tyr-item>
#[test]
fn version_names_the_build_commit() {
    use crate::cli::version_text;
    let commit = "4f2c9a1e07b3d5e6f708192a3b4c5d6e7f809123";
    assert_eq!(version_text("0.3.0", Some(commit)), "0.3.0 (4f2c9a1e07b3)");
    assert_eq!(version_text("0.3.0", Some("4f2c")), "0.3.0 (4f2c)");
    assert_eq!(version_text("0.3.0", None), "0.3.0");
    // Only hex digits name a commit: anything else is no build commit.
    assert!(tyr_core::api::stamp::is_commit(commit));
    assert!(!tyr_core::api::stamp::is_commit("abcdefabcdeé0123"));
    assert!(!tyr_core::api::stamp::is_commit(""));
    let help = crate::cli::Cli::command_with_logo(None).render_version();
    let expected = version_text(env!("CARGO_PKG_VERSION"), crate::cli::build_commit());
    assert_eq!(help, format!("tyr {expected}\n"));
}

/// <tyr-item id="3b9e7f21-6c4d-4a8e-b5f2-9d1c0e7a6b38" type="unittest">
/// Every argument of every operation has a flag or positional of the same name on its
/// command (snake_case as kebab-case), apart from listed exceptions with their reason.
/// <tyr-link type="verifies" target="0649049f-6c02-47b5-addd-a54162fe25dc"></tyr-link>
/// </tyr-item>
#[test]
fn arguments_have_the_same_names() {
    // (operation, argument, why the command differs)
    const EXCEPTIONS: &[(&str, &str, &str)] = &[
        (
            "doc",
            "file",
            "positional PATH: tyr doc also takes a directory, for the tree",
        ),
        ("edit_doc", "file", "positional PATH of tyr doc"),
        (
            "link",
            "from",
            "positionals ITEM [TYPE] ITEM, read as a sentence",
        ),
        ("link", "link_type", "the optional middle positional"),
        ("link", "to", "the last positionals"),
        (
            "unlink",
            "from",
            "positionals ITEM [TYPE] ITEM, as tyr link",
        ),
        ("unlink", "link_type", "the optional middle positional"),
        ("unlink", "to", "the last positionals"),
        (
            "set",
            "fields",
            "positionals NAME=VALUE… after the items: set's main argument",
        ),
    ];
    let cmd = crate::cli::Cli::command();
    let mut missing = Vec::new();
    for op in tyr_core::api::ops::operations() {
        let name = match op.name {
            "assign_ids" => "check",
            "edit_doc" => "doc",
            "edit_model" => "model",
            "known_gaps" => "known-gaps",
            n => n,
        };
        let sub = cmd.find_subcommand(name).unwrap();
        // What a user sees: long flags and positional value names, as JSON names.
        // Global flags (`--project`) apply to every command.
        let ids: Vec<String> = sub
            .get_arguments()
            .chain(cmd.get_arguments().filter(|a| a.is_global_set()))
            .flat_map(|a| {
                let mut n: Vec<String> = a
                    .get_long()
                    .map(|l| l.replace('-', "_"))
                    .into_iter()
                    .collect();
                if a.is_positional() {
                    n.extend(a.get_value_names().into_iter().flatten().flat_map(|v| {
                        v.split('|')
                            .map(|p| p.trim_matches(['[', ']', '.', '…']).to_lowercase())
                            .collect::<Vec<_>>()
                    }));
                }
                n
            })
            .collect();
        let schema = (op.args_schema)();
        let props = schema["properties"]
            .as_object()
            .cloned()
            .unwrap_or_default();
        for arg in props.keys() {
            let known = EXCEPTIONS.iter().any(|(o, a, _)| *o == op.name && a == arg);
            // A repeatable flag or positional is singular: `paths` is PATH…, `fields` --field.
            let singular = arg
                .strip_suffix('s')
                .is_some_and(|a| ids.iter().any(|i| i == a));
            // A bool that is on by default is turned off with --no-NAME.
            let negated = ids.iter().any(|i| *i == format!("no_{arg}"));
            // A batch (a list of objects) is read as JSON with --from.
            let batch = props[arg]["items"]["$ref"].is_string() && ids.iter().any(|i| i == "from");
            if !ids.contains(arg) && !known && !singular && !batch && !negated {
                missing.push(format!(
                    "{}.{arg} (tyr {name} has: {})",
                    op.name,
                    ids.join(", ")
                ));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "arguments without a flag of the same name:\n{}",
        missing.join("\n")
    );
}

/// <tyr-item id="062d8f67-7ae6-4565-a5b3-96b8fb9227cd" type="unittest">
/// `CHANGELOG.md` has a section for the version in `Cargo.toml`, or `[Unreleased]`
/// before it is released, and that section starts with `### Classified uses`, which is
/// not empty.
/// <tyr-link type="verifies" target="55cdd4c8-7a0d-4a55-81d0-b181f917783b"></tyr-link>
/// </tyr-item>
#[test]
fn changelog_has_this_version() {
    let log = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md"))
        .unwrap();
    let version = env!("CARGO_PKG_VERSION");
    let section = [format!("## [{version}]"), "## [Unreleased]".to_string()]
        .into_iter()
        .find_map(|h| {
            let at = log.lines().position(|l| l.starts_with(&h))?;
            let rest: Vec<&str> = log.lines().skip(at + 1).collect();
            let end = (rest.iter())
                .position(|l| l.starts_with("## "))
                .unwrap_or(rest.len());
            Some(rest[..end].join("\n"))
        })
        .unwrap_or_else(|| panic!("CHANGELOG.md has no section [{version}] or [Unreleased]"));
    let mut parts = section.trim_start().splitn(2, '\n');
    assert_eq!(
        parts.next(),
        Some("### Classified uses"),
        "the section of {version} starts with its classified uses"
    );
    let uses = parts.next().unwrap_or_default();
    let uses = &uses[..uses.find("\n### ").unwrap_or(uses.len())];
    assert!(
        !uses.trim().is_empty(),
        "the classified uses of {version} say what changed, or that nothing did"
    );
}

/// <tyr-item id="97dae88b-5a66-417b-b5d9-6ed807e78056" type="unittest">
/// The row for each command in the user guide's `docs/guide/commands.md` names every flag
/// the command has (long or short, its subcommands' too), apart from listed exceptions
/// with their reason, and its synopsis names no flag the command lacks.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn commands_doc_names_every_flag() {
    // (commands, flag, why the guide's rows leave it out)
    const EXCEPTIONS: &[(&str, &str, &str)] = &[(
        "set link unlink ref obsolete delete move model doc",
        "expected",
        "the hash agents pass; docs/guide/configuration.md, Editing behaviour, names it",
    )];
    let guide = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../docs/guide/commands.md"
    ))
    .unwrap();
    let start = guide
        .find("# Commands\n")
        .expect("docs/guide/commands.md: # Commands");
    let end = start
        + (guide[start..].find("\n**Paths.**"))
            .expect("docs/guide/commands.md: the end of the tables (**Paths.**)");
    let section = &guide[start..end];
    // `--name` not followed by more of a name; `-x` before a space, `]`, `\|`, `` ` `` or `)`.
    let names_long = |text: &str, long: &str| {
        let flag = format!("--{long}");
        text.match_indices(&flag).any(|(i, _)| {
            !text[i + flag.len()..].starts_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
        })
    };
    let names_short = |text: &str, short: char| {
        let flag = format!("-{short}");
        text.match_indices(&flag).any(|(i, _)| {
            !text[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                && text[i + flag.len()..].starts_with([' ', ']', '\\', '`', ')'])
        })
    };
    let cmd = crate::cli::Cli::command();
    let globals: Vec<&str> = cmd
        .get_arguments()
        .filter(|a| a.is_global_set())
        .filter_map(|a| a.get_long())
        .collect();
    let global_shorts: Vec<char> = (cmd.get_arguments())
        .filter(|a| a.is_global_set())
        .filter_map(|a| a.get_short())
        .collect();
    let mut misses = Vec::new();
    for sub in cmd.get_subcommands().filter(|s| !s.is_hide_set()) {
        let name = sub.get_name();
        if name == "help" {
            continue;
        }
        // `tyr pin` is not `tyr pins`.
        let row = section
            .lines()
            .find(|l| {
                l.strip_prefix(&format!("| `tyr {name}"))
                    .is_some_and(|r| r.starts_with([' ', '`']))
            })
            .unwrap_or_else(|| panic!("docs/guide/commands.md: no row for `tyr {name}`"));
        let synopsis = row.split_once("` | ").map_or(row, |(s, _)| s);
        // A subcommand's flags (`projects add --local`) are told in its parent's row.
        let args: Vec<&clap::Arg> = sub
            .get_arguments()
            .chain(sub.get_subcommands().flat_map(|s| s.get_arguments()))
            .filter(|a| !a.is_global_set() && !a.is_hide_set())
            .collect();
        for a in &args {
            let Some(long) = a.get_long().filter(|l| *l != "help") else {
                continue;
            };
            let excepted = EXCEPTIONS
                .iter()
                .any(|(c, f, _)| c.split(' ').any(|c| c == name) && *f == long);
            if !excepted
                && !names_long(row, long)
                && !a.get_short().is_some_and(|s| names_short(row, s))
            {
                misses.push(format!(
                    "tyr {name}: --{long} is not in its row in docs/guide/commands.md: name \
                     it in the synopsis or the Does, or add it to EXCEPTIONS in \
                     commands_doc_names_every_flag with why"
                ));
            }
        }
        // Every `--word` of the synopsis is a flag of this command or a global one.
        for (i, _) in synopsis.match_indices("--") {
            let word: String = synopsis[i + 2..]
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '-')
                .collect();
            let known = globals.contains(&word.as_str())
                || args.iter().any(|a| a.get_long() == Some(word.as_str()));
            if !word.is_empty() && !known {
                misses.push(format!(
                    "tyr {name}: the synopsis in docs/guide/commands.md names --{word}, \
                     which it does not have: take it out of the row's command cell, or name the \
                     flag as `tyr {name} --help` does"
                ));
            }
        }
        // And every `-x` of it, a short flag (`[-s WORDS]`, not `key-title` or `|-`).
        for (i, _) in synopsis.match_indices('-') {
            let mut after = synopsis[i + 1..].chars();
            let (Some(x), next) = (after.next(), after.next()) else {
                continue;
            };
            let alone = !synopsis[..i].ends_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                && x.is_ascii_alphabetic()
                && !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
            let known = global_shorts.contains(&x) || args.iter().any(|a| a.get_short() == Some(x));
            if alone && !known {
                misses.push(format!(
                    "tyr {name}: the synopsis in docs/guide/commands.md names -{x}, \
                     which it does not have: take it out of the row's command cell, or name the \
                     flag as `tyr {name} --help` does"
                ));
            }
        }
    }
    assert!(
        misses.is_empty(),
        "docs/guide/commands.md:\n{}",
        misses.join("\n")
    );
}

/// The `tyr` commands of the `sh` blocks of a Markdown text, each with its line: a line
/// that ends in `\` goes on, a comment, a pipe or a redirection ends one, and a pipe or an
/// option `--` may start one (`… | tyr model`, `claude mcp add tyr -- tyr mcp`).
/// Panics on a quote that is open at a block's end: what follows it would go unread.
fn commands_of(text: &str) -> Vec<(usize, Vec<String>)> {
    // The text before a comment: a `#` that starts a word outside quotes.
    fn code(line: &str) -> &str {
        let (mut quote, mut before) = (None, ' ');
        for (i, c) in line.char_indices() {
            match (quote, c) {
                (None, '#') if before.is_whitespace() => return &line[..i],
                (None, '\'' | '"') => quote = Some(c),
                (Some(q), c) if q == c => quote = None,
                _ => {}
            }
            before = c;
        }
        line
    }
    let mut out = Vec::new();
    let mut lines = text.lines().enumerate();
    while let Some((_, line)) = lines.next() {
        if line.trim() != "```sh" {
            continue;
        }
        let mut whole = String::new();
        for (n, line) in lines.by_ref().take_while(|(_, l)| l.trim() != "```") {
            if let Some(start) = line.strip_suffix('\\') {
                whole += start;
                continue;
            }
            whole += line;
            // A quoted text over several lines goes on too.
            let Ok(words) = crate::config::split_words(code(&whole)) else {
                whole.push('\n');
                continue;
            };
            whole.clear();
            let ends = |w: &String| ["|", ">", "<", "&&"].contains(&&**w);
            let mut rest = &words[..];
            while let Some(at) = rest.iter().position(|w| w == "tyr") {
                let before = at.checked_sub(1).map(|i| rest[i].as_str());
                let from = &rest[at..];
                let end = from.iter().position(ends).unwrap_or(from.len());
                if matches!(before, None | Some("|" | "--" | "&&")) {
                    out.push((n + 1, from[..end].to_vec()));
                    rest = &from[end..];
                } else {
                    rest = &from[1..];
                }
            }
        }
        assert_eq!(whole, "", "a quote or a `\\` is open at the end of a block");
    }
    out
}

/// <tyr-item id="5ae5e39c-6e62-4d77-8244-b267f1d30989" type="unittest">
/// Every `tyr` command in the `sh` blocks of README and the user guide is one the command
/// line takes: its command, flags and arguments parse. A renamed flag is found in a line
/// that goes on, after a pipe, after `--` and below a comment with an apostrophe.
/// <tyr-link type="verifies" target="54d9e751-8e2c-467d-875b-e37699396cd2"></tyr-link>
/// </tyr-item>
#[test]
fn guide_commands_parse() {
    use clap::Parser as _;
    let parses = |words: &[String]| crate::cli::Cli::try_parse_from(words).map(|_| ());
    let bad = "```sh\ntyr info # the project's\ntyr check \\\n  --strictly  # so\nx | tyr model --form -\n\
               add tyr -- tyr mcp --read > a\ntyr check # --none\n```\n";
    let found = commands_of(bad);
    assert_eq!(found.len(), 5, "{found:?}");
    assert_eq!(found[1].0, 4, "{found:?}");
    let refused = found.iter().filter(|(_, w)| parses(w).is_err()).count();
    assert_eq!(refused, 3, "{found:?}");

    let root = std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
    let mut files = vec![root.join("README.md")];
    for f in std::fs::read_dir(root.join("docs/guide")).unwrap() {
        files.push(f.unwrap().path());
    }
    let (mut count, mut wrong) = (0, Vec::new());
    for file in files
        .iter()
        .filter(|f| f.extension().is_some_and(|x| x == "md"))
    {
        for (line, words) in commands_of(&std::fs::read_to_string(file).unwrap()) {
            count += 1;
            if let Err(e) = parses(&words) {
                wrong.push(format!(
                    "{}:{line}: {}\n{e}",
                    file.display(),
                    words.join(" ")
                ));
            }
        }
    }
    assert!(count > 80, "only {count} commands found");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// <tyr-item id="2ba2dd64-f0be-4d77-a92d-7f80a13eaa60" type="unittest">
/// Every command runs the registry operation a table names, every operation of the
/// registry among them, and takes the write lock exactly when the registry says its
/// call writes: `review` with `--list` or without items, `set --check`, `model --check` and the reading
/// commands do not; `tyr edit` and `projects add` and `remove` are no operation and
/// take none.
/// <tyr-link type="verifies" target="16a84ad6-561f-4a15-9361-2968ba3424d1"></tyr-link>
/// <tyr-link type="verifies" target="75b6de97-8f77-48bd-b3c7-5bb0547bb5f5"></tyr-link>
/// </tyr-item>
#[test]
fn commands_write_as_the_registry_says() {
    use clap::Parser;
    let table: &[(&str, &str, bool)] = &[
        ("create sw_req reqs.md --title T", "create", true),
        ("create sw_req --after SW-1", "create", true),
        ("create sw_req --before SW-1", "create", true),
        ("create sw_req --from items.json", "create", true),
        // Only printed.
        ("create sw_req --title T", "create", false),
        ("create sw_req a.md --prose T --check", "create", false),
        ("create sw_req a.md --from i.json --check", "create", false),
        ("link SW-1 SYS-1", "link", true),
        ("link -q true refines SYS-1", "link", true),
        ("ref SW-1 SW-2", "ref", true),
        ("ref SW-1 --all", "ref", true),
        ("ref SW-1 --all --check", "ref", false),
        ("unlink SW-1 SYS-1", "unlink", true),
        ("set SW-1 --title T", "set", true),
        ("set SW-1 SW-2 status=draft", "set", true),
        ("set -q true status=draft --check", "set", false),
        ("delete SW-1", "delete", true),
        ("move SW-1 --after SW-2", "move", true),
        ("obsolete SW-1", "obsolete", true),
        ("check --fix", "assign_ids", true),
        ("check", "check", false),
        ("review SW-1", "review", true),
        ("review --list SW-1", "review", false),
        ("review SW-1 --undo", "review", true),
        ("review", "review", false),
        ("review --group 5b1e09c2a7d4f310", "review", true),
        ("review SW-1 --group 5b1e09c2a7d4f310", "review", true),
        ("review -q true", "review", false),
        ("doc a.md --replace a --with b", "edit_doc", true),
        ("doc a.md", "doc", false),
        ("model --replace a --with b", "edit_model", true),
        ("model --check", "edit_model", false),
        ("model --check --replace a --with b", "edit_model", false),
        ("model", "model", false),
        ("init", "init", true),
        ("info", "info", false),
        ("report --base main", "report", false),
        ("coverage", "coverage", false),
        ("known-gaps", "known_gaps", false),
        ("known-gaps --strict --rule verifies", "known_gaps", false),
        (
            "known-gaps --add --rule verifies --reason R",
            "known_gaps",
            true,
        ),
        (
            "known-gaps --add --rule verifies --reason R --check",
            "known_gaps",
            false,
        ),
        ("events run.log", "events", false),
        ("list", "list", false),
        ("show SW-1", "show", false),
        ("trace SW-1", "trace", false),
        ("impact SW-1", "impact", false),
        ("log", "log", false),
        ("diff", "diff", false),
        ("projects", "projects", false),
        ("pins", "pins", false),
        ("pin SW-1", "pin", false),
        ("unpin SW-1", "unpin", false),
    ];
    let parse = |line: &str| {
        let argv = std::iter::once("tyr").chain(line.split(' '));
        crate::cli::Cli::try_parse_from(argv)
            .unwrap_or_else(|e| panic!("{line}: {e}"))
            .command
    };
    for &(line, name, written) in table {
        let cmd = parse(line);
        assert_eq!(operation(&cmd).map(|o| o.0), Some(name), "{line}");
        assert_eq!(writes(&cmd), written, "{line}");
    }
    // A new operation needs a row, and so a command that runs it.
    for op in tyr_core::api::ops::operations() {
        assert!(
            table.iter().any(|r| r.1 == op.name),
            "no row runs operation {}",
            op.name
        );
    }
    for line in ["edit SW-1", "projects add x ../x", "projects remove x"] {
        let cmd = parse(line);
        assert!(operation(&cmd).is_none() && !writes(&cmd), "{line}");
    }
}

/// <tyr-item id="17576f1a-93af-4701-8e96-cdfd771fff44" type="unittest">
/// Every operation of the core registry has a CLI subcommand, and a requirement in
/// `reqs/sw` names it (`tyr NAME`, for the three that are flags of another command with
/// the flag): an operation nobody wrote a requirement for fails here, where coverage,
/// which starts from the requirements, can't see it.
/// <tyr-link type="verifies" target="0649049f-6c02-47b5-addd-a54162fe25dc"></tyr-link>
/// </tyr-item>
#[test]
fn every_operation_has_a_command() {
    let cmd = crate::cli::Cli::command();
    let subs: Vec<&str> = cmd.get_subcommands().map(|c| c.get_name()).collect();
    let reqs = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../reqs/sw");
    let reqs: Vec<String> = (std::fs::read_dir(&reqs).unwrap())
        .map(|e| std::fs::read_to_string(e.unwrap().path()).unwrap())
        .collect();
    // The commands the requirements name, each without its `tyr `.
    let named: Vec<&str> = (reqs.iter())
        .flat_map(|t| t.split("`tyr ").skip(1))
        .filter_map(|t| t.split('`').next())
        .collect();
    for op in tyr_core::api::ops::operations() {
        // `assign_ids` is `check --fix` on the command line, `edit_doc` is
        // `doc --replace` and `doc --add`.
        let (name, flag) = match op.name {
            "assign_ids" => ("check", Some("fix")),
            "edit_doc" => ("doc", Some("replace")),
            "edit_model" => ("model", Some("replace")),
            "known_gaps" => ("known-gaps", Some("add")),
            n => (n, None),
        };
        assert!(
            subs.contains(&name),
            "no `tyr {name}` for operation {}",
            op.name
        );
        if let Some(f) = flag {
            let sub = cmd.find_subcommand(name).unwrap();
            assert!(sub.get_arguments().any(|a| a.get_id() == f), "no --{f}");
        }
        let flag = flag.map(|f| format!("--{f}"));
        assert!(
            named.iter().any(|c| {
                let mut words = c.split_whitespace();
                words.next() == Some(name)
                    && (flag.as_deref()).is_none_or(|f| words.any(|w| w == f))
            }),
            "no requirement in reqs/sw names `tyr {name}{}`, operation {}: write one, then its test",
            flag.map_or(String::new(), |f| format!(" {f}")),
            op.name
        );
    }
}

/// <tyr-item id="0c6a1f0e-8a53-4d0c-9a4f-6b1d6f2f7a11" type="unittest">
/// What git answers is kept over a whole command only when it ends by itself: not for a server,
/// a terminal UI, also one that any command opens with `--tui`, or an editor.
/// <tyr-link type="verifies" target="71f95ec6-688c-47be-ad47-379a4df7236b"></tyr-link>
/// </tyr-item>
#[test]
fn what_waits_for_the_user_keeps_no_answers() {
    let ends = |line: &str| {
        let words = ["tyr"].into_iter().chain(line.split(' '));
        let m = crate::cli::Cli::command_with_logo(None).try_get_matches_from(words);
        ends_by_itself(&m.unwrap_or_else(|e| panic!("{line}: {e}")))
    };
    for line in [
        "report --base v1",
        "events r.log",
        "log",
        "check",
        "set A-1 k=v",
        "create req a.md",
    ] {
        assert!(ends(line), "{line}");
    }
    for line in [
        "tui",
        "webui",
        "mcp",
        "mcp --port 0",
        "edit A-1",
        "create req a.md --edit",
    ] {
        assert!(!ends(line), "{line}");
    }
    let mut with_tui = 0;
    for c in crate::cli::Cli::command().get_subcommands() {
        if c.get_arguments().any(|a| a.get_long() == Some("tui")) {
            let item = if ["show", "doc", "trace", "events"].contains(&c.get_name()) {
                " A-1"
            } else {
                ""
            };
            let line = format!("{}{item} --tui", c.get_name());
            assert!(!ends(&line), "{line}");
            with_tui += 1;
        }
    }
    assert!(with_tui > 5);
}

/// <tyr-item id="ea574d0b-9b31-4131-b1b3-32c3a5b5c964" type="unittest" runs_on="linux">
/// The program's allocator on Linux is mimalloc, and none of its memory asks for huge
/// pages, also after a large allocation.
/// <tyr-link type="verifies" target="618510f7-9e9f-45d1-83ac-ef499c010883"></tyr-link>
/// </tyr-item>
#[cfg(target_os = "linux")]
#[test]
fn linux_memory() {
    // Without its attribute the static is dead code, which clippy refuses.
    let _: &mimalloc::MiMalloc = &super::GLOBAL;
    let block = std::hint::black_box(vec![1u8; 64 << 20]);
    let maps = std::fs::read_to_string("/proc/self/smaps").unwrap();
    let mut flags = maps.lines().filter_map(|l| l.strip_prefix("VmFlags:"));
    assert!(flags.clone().count() > 0, "{maps}");
    // `hg`: madvise(MADV_HUGEPAGE), which mimalloc calls without its feature `no_thp`.
    let huge = flags.find(|f| f.split_whitespace().any(|f| f == "hg"));
    assert_eq!(huge, None);
    drop(block);
}

/// <tyr-item id="ef634947-21c6-49ec-afbb-f0a76c8d2a4d" type="unittest">
/// The command line is built and parsed within a 640 KB stack in the debug build the
/// tests use, where frames are largest. tyr has 8 MB for it on every system; the limit
/// finds a command line whose frames grew by leaps, as when the flags of all commands
/// stood in one frame of 820 KB.
/// <tyr-link type="verifies" target="338105a8-f20c-4afb-9622-298371feacdc"></tyr-link>
/// </tyr-item>
#[test]
fn command_line_fits_a_small_stack() {
    // A stack overflow aborts all the tests, naming only the thread: named, it says
    // which test overflowed. Linux needed 462 KB in 2026-12, Windows up to a tenth more.
    let kb = 640;
    let parse = || {
        for args in [
            &["tyr", "--help"][..],
            &["tyr", "doc", "--help"],
            &["tyr", "check", "--strict"],
            &["tyr", "set", "SW-1", "market+=uk"],
            &["tyr", "list", "-q", "true", "--group-by", "type"],
        ] {
            let m = crate::cli::Cli::command_with_logo(None).try_get_matches_from(args);
            if let Ok(m) = m {
                <crate::cli::Cli as clap::FromArgMatches>::from_arg_matches(&m).unwrap();
            }
        }
    };
    std::thread::Builder::new()
        .name(format!("command line in {kb} KB"))
        .stack_size(kb * 1024)
        .spawn(parse)
        .unwrap()
        .join()
        .unwrap_or_else(|_| panic!("the command line needs more than {kb} KB of stack"));
}
