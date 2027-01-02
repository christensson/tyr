//! The program `tyr`: each command read (`cli.rs`), run through the core and its result
//! printed (`render.rs`), with the write lock around a write, the hints and the exit codes.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{CommandFactory, FromArgMatches};
use clap_complete::env::{CompleteEnv, Shells};
use serde::Serialize;

mod cli;
mod complete;
mod config;
mod difftext;
mod editor;
mod logo;
#[cfg(feature = "mcp")]
mod mcp;
#[cfg(any(feature = "tui", feature = "webui"))]
mod opener;
mod out_file;
mod render;
mod selftest;
#[cfg(feature = "tui")]
mod tui;
#[cfg(any(feature = "webui", feature = "mcp-http"))]
mod webui;

use crate::cli::{
    CheckCli, Cli, ColorArg, Command, CompletionsCli, ConfigCli, DeleteCli, DiffStyle, DocCli,
    EditCli, Format, ImpactCli, InfoCli, InitCli, LinkCli, LogCli, McpCli, ModelCli, MoveCli,
    ObsoleteCli, PinCli, PinsCli, ProjectsCli, RefCli, ReviewCli, SchemaCli, SelfTestCli, SetCli,
    ShowCli, TuiCli, UnlinkCli, UnpinCli,
};
use crate::out_file::OutFile;
use crate::render::{LinkText, Styles, Text};
use tyr_core::api::{self, Access, At, Workspace};
use tyr_core::graph::ItemRef;
use tyr_core::lock::cut_off;
use tyr_core::model::Model;
use tyr_core::shell::{self, Word};
use tyr_core::written::Form;

/// The allocator on Linux, whichever C library tyr is built for (ADR 0072): musl's has one lock
/// for all threads, and glibc's keeps what a server of many projects has freed.
#[cfg(target_os = "linux")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

/// Standard input as a command read it before taking the write lock ([`stdin_first`]),
/// until the argument it is for takes it.
static STDIN: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

/// Standard input, whole: as [`stdin_first`] read it, else read now.
fn stdin_text(what: &str) -> Result<String> {
    if let Some(t) = STDIN.lock().unwrap_or_else(|e| e.into_inner()).take() {
        return Ok(t);
    }
    let mut t = String::new();
    std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)
        .with_context(|| format!("cannot read {what} from standard input"))?;
    Ok(t)
}

/// Read standard input now when the command `cmd`, run in `dir`, takes an argument from it
/// (`--text -`, `--from -`, `NAME=@-` for a long field): before it takes the write lock,
/// which is never held while a person may still be typing, or a pipe filling.
fn stdin_first(cmd: &Command, dir: &Path) -> Result<()> {
    let (text, from, fields): (_, _, Vec<&String>) = match cmd {
        Command::Create(a) if a.prose.as_deref() == Some("-") => {
            (&a.prose, &a.from, a.field.iter().collect())
        }
        Command::Create(a) => (&a.text, &a.from, a.field.iter().collect()),
        Command::Set(a) => (&a.text, &a.from, a.args.iter().chain(&a.field).collect()),
        Command::Doc(d) => (&None, &d.from, Vec::new()),
        _ => return Ok(()),
    };
    let dash = |v: &Option<String>| v.as_deref() == Some("-");
    let field = || {
        let named: Vec<&str> = fields
            .iter()
            .filter_map(|f| f.split_once('=').filter(|(_, v)| *v == "@-"))
            .map(|(n, _)| n.trim())
            .collect();
        !named.is_empty()
            && Model::discover(dir).is_ok_and(|m| {
                named
                    .iter()
                    .any(|n| (m.items.iter()).any(|t| t.field(n).is_some_and(|f| f.kind.is_long())))
            })
    };
    if dash(text) || dash(from) || field() {
        let t = stdin_text("the input")?;
        *STDIN.lock().unwrap_or_else(|e| e.into_inner()) = Some(t);
    }
    Ok(())
}

/// How long a command waits for the project's write lock (ADR 0022). A person at a
/// terminal is told whom it waits for after 1.5 s and can stop it with Ctrl+C at any time;
/// the limit is for scripts and agents that run tyr unattended: longer than any real write
/// takes (a `check --fix` of a large project, seconds), shorter than the two minutes an
/// agent's shell often allows a command, so that the error naming the holder reaches it.
const WAIT: std::time::Duration = std::time::Duration::from_secs(60);

/// Take the write lock of the project at `root` for a command, saying on standard error
/// whom it waits for, and what the write before it left when that was cut off.
fn write_lock(root: &Path) -> tyr_core::Result<tyr_core::lock::WriteLock> {
    let lock = tyr_core::lock::WriteLock::wait(root, tyr_core::lock::limit(WAIT), &|h| {
        eprintln!("{}", h.waiting())
    })?;
    if let Some(left) = lock.left() {
        eprintln!("{left}");
    }
    Ok(lock)
}

/// Say on standard error what the last write to the project `dir` is in left when it was cut
/// off: for a server, whose first write may come late.
#[cfg(any(feature = "mcp", feature = "webui"))]
fn say_cut_off(dir: &Path) {
    let model = Model::find_plain(dir).ok();
    if let Some(left) = (model.as_deref().and_then(Path::parent)).and_then(cut_off::left) {
        eprintln!("{left}");
    }
}

/// What `projects add --local` in `dir` locks: the project `dir` is part of, else `dir`
/// itself.
fn lock_root(dir: &Path) -> PathBuf {
    (Model::find_plain(dir).ok())
        .and_then(|m| m.parent().map(Path::to_path_buf))
        .unwrap_or_else(|| dir.to_path_buf())
}

/// Whether `p` is a Markdown file of the project that holds no items yet: any, read
/// as a document whether or not an item type's paths allow it (ADR 0039).
fn unitemized(ws: &Workspace, p: &str) -> bool {
    let model = &ws.project().model;
    tyr_core::api::document::rel_file(ws, p).is_ok_and(|(path, rel)| {
        ws.project().doc(&rel).is_none()
            && path.is_file()
            && model
                .file_type_for(&path)
                .is_some_and(|ft| ft.is_markdown())
    })
}

/// Why the file `p`, which holds no items, has nothing to show: only a Markdown file's
/// text is shown, and an extension commonly Markdown's may not be the model's.
fn no_items(ws: &Workspace, p: &str) -> String {
    let mut m = format!("no items in '{p}', and only a Markdown file's text is shown");
    let ext = Path::new(p)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase());
    if let Some(e) = ext.filter(|e| matches!(e.as_str(), "md" | "markdown" | "mdx" | "mkd")) {
        let model = &ws.project().model;
        if model
            .file_type_for(&ws.locate(p))
            .is_none_or(|ft| !ft.is_markdown())
        {
            m.push_str(&format!(
                ": .{e} is not an extension of the model's Markdown file type (add it to the `markdown` file type's extensions under `files:` in tyr-model.yaml)"
            ));
        }
    }
    m
}

/// Whether an item may be made of the text of `p`: an item type allows its path and the
/// scan reads it (not hidden or ignored, where a made item would never be found).
fn makeable(ws: &Workspace, p: &str) -> bool {
    tyr_core::api::document::rel_file(ws, p).is_ok_and(|(_, rel)| {
        (tyr_core::scan::markdown_files(&ws.project().model).into_iter())
            .any(|(f, types)| f == rel && !types.is_empty())
    })
}

/// A text argument as given, or read from standard input when it is `-`.
fn text_or_stdin(text: Option<String>, what: &str) -> Result<Option<String>> {
    match text.as_deref() {
        Some("-") => Ok(Some(stdin_text(what)?)),
        _ => Ok(text),
    }
}

/// `NAME=@FILE` and `NAME=@-` for a text or markdown field (one of several lines, ADR
/// 0027): the value read from the file or standard input. `NAME=@@…` writes a value that
/// starts with `@`. Other fields keep a value starting with `@` as it is.
fn long_values(ws: &Workspace, fields: Vec<String>) -> Result<Vec<String>> {
    let model = &ws.project().model;
    let long = |n: &str| (model.items.iter()).any(|t| t.field(n).is_some_and(|f| f.kind.is_long()));
    let mut stdin_used = false;
    fields
        .into_iter()
        .map(|pair| {
            let Some((name, value)) = pair.split_once('=') else {
                return Ok(pair);
            };
            if !long(name.trim()) {
                return Ok(pair);
            }
            let Some(src) = value.strip_prefix('@') else {
                return Ok(pair);
            };
            let text = if src.starts_with('@') {
                src.to_string()
            } else if src == "-" {
                if stdin_used {
                    bail!("only one field can read standard input (`{name}=@-`)");
                }
                stdin_used = true;
                stdin_text(&format!("field '{name}'"))?
            } else {
                std::fs::read_to_string(src)
                    .with_context(|| format!("cannot read {src} for field '{name}'"))?
            };
            Ok(format!("{name}={text}"))
        })
        .collect()
}

/// The words of `tyr set`: the items, then the fields. The first word is an item whatever
/// it holds (a document's path may have a `=`), and so are those up to the first
/// `NAME=VALUE`; with a query there are none.
fn items_then_fields(mut args: Vec<String>, query: bool) -> Result<(Vec<String>, Vec<String>)> {
    let first = usize::from(!query);
    let at = (args.iter().skip(first))
        .position(|a| a.contains('='))
        .map_or(args.len(), |n| n + first);
    let fields = args.split_off(at.min(args.len()));
    if query && let Some(item) = args.first() {
        bail!(tyr_core::err!(
            InvalidInput,
            "give the items or --query, not both: '{item}' is no NAME=VALUE"
        ));
    }
    Ok((args, fields))
}

/// A batch for `--from`: a JSON list, from a file or `-` for standard input.
fn read_json_list<T: tyr_core::api::ops::Arguments>(from: &str) -> Result<Vec<T>> {
    let json = if from == "-" {
        stdin_text("the list")?
    } else {
        std::fs::read_to_string(from).with_context(|| format!("cannot read {from}"))?
    };
    let list: Vec<T> = serde_json::from_str(&json).map_err(|e| {
        tyr_core::err!(
            InvalidInput,
            "--from {from}: {}",
            tyr_core::api::ops::said::<Vec<T>>(
                &e,
                &serde_json::from_str(&json).unwrap_or_default()
            )
        )
    })?;
    if list.is_empty() {
        return Err(tyr_core::err!(InvalidInput, "--from {from}: the list is empty").into());
    }
    Ok(list)
}

/// The skill for AI assistants, without its front matter: `tyr guide`.
const GUIDE_FILE: &str = include_str!("../../../skills/tyr-requirements/SKILL.md");
pub(crate) fn guide() -> &'static str {
    GUIDE_FILE
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map_or(GUIDE_FILE, |(_, body)| body.trim_start())
}

/// The stack of the thread tyr runs on, all of it: completion, the command line, every
/// command. What Linux and macOS give a main thread, where Windows gives 1 MB.
const STACK_SIZE: usize = 8 * 1024 * 1024;

fn main() -> ExitCode {
    // Run on a thread with a stack of known size, the same on every system.
    match std::thread::Builder::new()
        .name("main".into())
        .stack_size(STACK_SIZE)
        .spawn(tyr_main)
        .map(|t| t.join())
    {
        Ok(Ok(code)) => code,
        // A panic was reported by the thread already.
        Ok(Err(_)) => ExitCode::from(101),
        Err(e) => {
            eprintln!("error: cannot start: {e}");
            ExitCode::from(2)
        }
    }
}

fn tyr_main() -> ExitCode {
    // The stamp of a report names this tyr (`--stamp`).
    tyr_core::api::stamp::set_tool(env!("CARGO_PKG_VERSION"), cli::build_commit());
    // When the shell asks for completions, answer and exit before normal parsing.
    CompleteEnv::with_factory(Cli::command).complete();

    let given: Vec<_> = std::env::args_os().collect();
    let args: Vec<String> = (given.iter())
        .map(|a| a.to_string_lossy().into_owned())
        .collect();
    // `tyr` alone asks what tyr can do: the short help, on stdout, and no error.
    if args.len() == 1 {
        let mut cmd = Cli::command_with_logo(None);
        let _ = cmd.print_help();
        return ExitCode::SUCCESS;
    }
    let matches = Cli::command_with_logo(Cli::color_in(&args)).get_matches_from(given);
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };
    anstream::ColorChoice::write_global(match cli.global.color {
        ColorArg::Auto => anstream::ColorChoice::Auto,
        ColorArg::Always => anstream::ColorChoice::Always,
        ColorArg::Never => anstream::ColorChoice::Never,
    });
    // What a command says is of the state at its start.
    let once = ends_by_itself(&matches).then(tyr_core::vcs::once);
    let failed = run(cli);
    drop(once);
    match failed {
        Ok(code) => code,
        Err(e) => {
            let s = Styles {
                color: true,
                tools: false,
            };
            let said = arguments_as_flags(&format!("{e:#}"), &matches);
            let _ = writeln!(anstream::stderr(), "{} {said}", s.err("error:"));
            ExitCode::from(2)
        }
    }
}

/// Whether a command runs to its end without waiting for anyone, so that git may be asked each
/// question once for it: not a server, a terminal UI or one that opens an editor, during which
/// the history changes.
fn ends_by_itself(matches: &clap::ArgMatches) -> bool {
    let Some((name, given)) = matches.subcommand() else {
        return false;
    };
    let flag = |f: &str| matches!(given.try_get_one::<bool>(f), Ok(Some(true)));
    !(["tui", "webui", "mcp", "edit"].contains(&name) || flag("tui") || flag("edit"))
}

/// An error of the operations, which name their arguments as JSON and MCP do
/// (`` `before` ``), with the flags of the command that was run (`` `--before` ``). A list
/// given with `--from` is JSON, so there the names stay.
fn arguments_as_flags(message: &str, matches: &clap::ArgMatches) -> String {
    let Some((name, given)) = matches.subcommand() else {
        return message.to_string();
    };
    let command = Cli::command();
    let Some(command) = command.find_subcommand(name) else {
        return message.to_string();
    };
    let from_list = command.get_arguments().any(|a| {
        a.get_long() == Some("from")
            && given.value_source(a.get_id().as_str())
                == Some(clap::parser::ValueSource::CommandLine)
    });
    if from_list {
        return message.to_string();
    }
    (command.get_arguments())
        .filter_map(clap::Arg::get_long)
        .fold(message.to_string(), |m, long| {
            m.replace(
                &format!("`{}`", long.replace('-', "_")),
                &format!("`--{long}`"),
            )
        })
}

fn out(text: &str) -> Result<()> {
    let mut o = anstream::stdout();
    match o.write_all(text.as_bytes()).and_then(|_| o.flush()) {
        // A closed pipe (e.g. `tyr list | head`) is not an error.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        r => r.context("cannot write output"),
    }
}

/// Like [`out`], streaming: false once the reader has gone (a closed pipe), so the caller
/// can stop producing.
fn out_more(text: &str) -> tyr_core::Result<bool> {
    let mut o = anstream::stdout();
    match o.write_all(text.as_bytes()).and_then(|_| o.flush()) {
        Ok(()) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(false),
        Err(e) => Err(tyr_core::err!(Io, "cannot write output: {e}")),
    }
}

fn emit<T: Serialize>(
    format: Format,
    value: &T,
    text: impl FnOnce(&Styles) -> String,
) -> Result<()> {
    match format {
        Format::Json => out(&format!("{}\n", serde_json::to_string_pretty(value)?)),
        Format::Text => out(&text(&Styles {
            color: true,
            tools: false,
        })),
        Format::Html => Err(only_reports_are_html()),
    }
}

fn only_reports_are_html() -> anyhow::Error {
    let said = "only `tyr report` and `tyr self-test` write HTML: leave out --format, or give text \
                or json";
    tyr_core::err!(InvalidInput, "{said}").into()
}

fn run(cli: Cli) -> Result<ExitCode> {
    // Before anything is read or written.
    let writes_html = matches!(cli.command, Command::Report(_) | Command::SelfTest(_));
    if cli.global.format == Some(Format::Html) && !writes_html {
        return Err(only_reports_are_html());
    }
    // Who writes, in `TYR_LOCK_TRACE`'s lines.
    tyr_core::lock::front_end(match &cli.command {
        Command::Mcp(McpCli { port: None, .. }) => "stdio",
        Command::Mcp(_) | Command::Webui(_) => "server",
        Command::Tui(_) => "tui",
        _ => "cli",
    });
    let cwd = std::env::current_dir().context("cannot determine the current directory")?;
    let dir = match &cli.global.dir {
        Some(d) => cwd.join(d),
        None => cwd.clone(),
    };
    // Where `report --out` writes: never in the folder of `--project`.
    let started = dir.clone();
    config::set_locations(config::build_locations(
        &cli.global.project_path,
        cli.global.no_externals,
    )?);
    // --project: run in that project, as if tyr had been started there (ADR 0013).
    let mut cli = cli;
    // `list` keeps its own `project`: that project's items seen from here, with the links
    // this project writes into them.
    // An external project without `vcs:` reads its history through the opening one's.
    let mut home = None;
    let dir = match cli.global.project.as_deref() {
        None => dir,
        Some(p) if matches!(cli.command, Command::List(_)) => {
            if let Command::List(a) = &mut cli.command {
                a.project = Some(p.to_string());
            }
            dir
        }
        Some(p) => {
            let s = api::projects::served(At::From(&dir), config::locations(), p)?;
            if let Command::Init(InitCli { id, .. }) = &mut cli.command
                && !s.home
                && id.is_none()
            {
                *id = Some(s.id.clone());
            }
            // Read-only from here (`readonly: true`): a write names this command in the
            // external's own directory.
            let args: Vec<String> = (std::env::args_os().skip(1))
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            home = s.home_project(&command_elsewhere(&args));
            // It is run in its own folder, never in a project above it or another in its place.
            // What makes it or says where it is runs without it.
            let without = matches!(cli.command, Command::Init(_) | Command::Projects(_));
            if home.is_some() && !without {
                api::holds(&s.dir, &s.id, matches!(cli.command, Command::Model(_)))?;
            }
            s.dir
        }
    };
    // An external's place is known: never a project above it.
    let at = match home {
        Some(_) => At::In(&dir),
        None => At::From(&dir),
    };
    // With -C, a relative path not found there is looked up where tyr was started.
    let open_for = |access: Access, write: bool| -> Result<Workspace> {
        let locations = crate::config::locations();
        let ws = match write {
            // The write's edits and the read after it take the parses of the scan.
            true => Workspace::open_for_write(at, access, locations)?.leaking(),
            false => Workspace::open_at(at, access, locations)?,
        };
        Ok(ws.with_shell_dir(cwd.clone()).with_home(home.clone()))
    };
    let open = |access: Access| open_for(access, false);
    // An external this project's model marks `readonly: true` (`--project`): why a write
    // there is refused, for the commands that write without an operation's check.
    let read_only = (home.as_ref()).and_then(|h| {
        let command = h.read_only.as_ref()?;
        Some(api::projects::read_only_here(&h.id, &dir, command))
    });
    // A server asks that model again before each write; one started here while the project is
    // marked so stays read-only until it is started again.
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    let opened_by = |marked: bool| {
        let home = home.as_ref()?;
        let opener = api::projects::Opener::new(home, &dir, config::locations());
        Some(opener.opened_here().started_read_only(marked))
    };
    let refuse = |why: &Option<String>| -> Result<()> {
        match why {
            Some(why) => Err(tyr_core::err!(ReadOnly, "{why}").into()),
            None => Ok(()),
        }
    };
    // A server there serves it read-only, saying so.
    #[cfg_attr(not(feature = "mcp"), allow(unused_variables))]
    let served_read_only = |why: &Option<String>| match why {
        Some(why) => {
            eprintln!("note: {why}; serving it read-only");
            true
        }
        None => false,
    };
    let given = cli.global.format;
    let f = given.unwrap_or(Format::Text);
    // Whether the command writes, as the registry decides (SW-ARCH-4).
    let write = writes(&cli.command);
    if write && for_the_ui(&cli.command) {
        return Err(tyr_core::err!(
            InvalidInput,
            "--readonly and --no-mouse go with --tui; this command changes files: leave them out"
        )
        .into());
    }
    if let Some(why) = ignored(&cli.command, given) {
        return Err(tyr_core::err!(InvalidInput, "{why}").into());
    }
    match cli.command {
        Command::Init(InitCli { force, id, index }) => {
            refuse(&read_only)?;
            let _lock = write_lock(&api::init::lock_root(&dir))?;
            init(&dir, f, force, id, index)
        }
        Command::Projects(ProjectsCli {
            action: Some(action),
            // Of the list, not of an action.
            all: _,
        }) => {
            let loc = config::locations();
            // `--local` writes a file of the project; without it, one of the user's.
            let _lock = match &action {
                cli::ProjectsAction::Add { local: true, .. }
                | cli::ProjectsAction::Remove { local: true, .. } => {
                    refuse(&read_only)?;
                    Some(write_lock(&lock_root(&dir))?)
                }
                _ => None,
            };
            let (r, verb) = match action {
                cli::ProjectsAction::Add { args, local, force } => {
                    let (id, path) = match args.as_slice() {
                        [] => (None, None),
                        [p] => (None, Some(Path::new(p))),
                        [id, p, ..] => (Some(id.as_str()), Some(Path::new(p))),
                    };
                    let r = api::projects::add(&dir, &loc, id, path, local, force)?;
                    (r, "recorded")
                }
                cli::ProjectsAction::Remove { id, local } => {
                    (api::projects::remove(&dir, &loc, &id, local)?, "removed")
                }
            };
            emit(f, &r, |s| {
                let used = (r.used.as_ref())
                    .map_or(String::new(), |u| format!("  {}\n", s.warn(&u.words())));
                format!(
                    "{verb} {} at {}\n  {}\n{used}",
                    s.id(&r.id),
                    r.path,
                    s.dim(&format!("in {}", r.file))
                )
            })?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Completions(CompletionsCli { shell }) => completions(shell.name()),
        Command::Guide => {
            print!("{}", guide());
            Ok(ExitCode::SUCCESS)
        }
        Command::SelfTest(SelfTestCli {
            out,
            work,
            cases,
            bless,
            events,
        }) => {
            let cases = cases.map(|c| cwd.join(c));
            let options = selftest::Options {
                out,
                work,
                cases,
                bless,
                events,
            };
            selftest::run(options, given)
        }
        Command::Config(ConfigCli { init }) => config_command(init, f),
        #[cfg(feature = "mcp")]
        Command::Mcp(McpCli {
            readonly,
            write_externals,
            files,
            port: None,
            ..
        }) => {
            let marked = served_read_only(&read_only);
            let opened_by = opened_by(marked && !readonly);
            let readonly = marked || readonly;
            say_cut_off(&dir);
            let externals = write_externals && !readonly;
            crate::mcp::run(&dir, readonly, externals, files, opened_by)?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "mcp-http")]
        Command::Mcp(mut a) => {
            let marked = served_read_only(&read_only);
            let opened_by = opened_by(marked && !a.readonly);
            if marked {
                (a.readonly, a.write_externals, a.files) = (true, false, false);
            }
            say_cut_off(&dir);
            crate::webui::mcp_http(&dir, a, opened_by)?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(all(feature = "mcp", not(feature = "mcp-http")))]
        Command::Mcp(McpCli { .. }) => {
            bail!("this tyr was built without MCP over HTTP (feature 'mcp-http')")
        }
        #[cfg(feature = "webui")]
        Command::Webui(mut a) => {
            let marked = served_read_only(&read_only);
            let opened_by = opened_by(marked && !a.readonly);
            if marked {
                (a.readonly, a.write_externals, a.mcp_files) = (true, false, false);
            }
            let global = &cli.global;
            let dirs = (global.dir.iter()).map(|d| ("-C", d.display().to_string()));
            let paths = (global.project_path.iter()).map(|p| ("--project-path", p.clone()));
            let started = tyr_server::report::Started {
                global: dirs.chain(paths).collect(),
                project: global.project.clone(),
                home: home.clone(),
                dir: cwd.clone(),
            };
            let results = match a.events.is_empty() {
                true => None,
                false => {
                    let ws = open(Access::ReadOnly)?;
                    let item: Vec<String> = a.item.iter().chain(&a.more).cloned().collect();
                    api::report::refuse_left_out(&ws, &item, &a.events, "webui")?;
                    Some(crate::webui::results_named(
                        &ws,
                        a.events.clone(),
                        a.head.clone(),
                    )?)
                }
            };
            if let Some(more) = a.more.first() {
                anyhow::bail!("tyr webui takes one ITEM, and '{more}' is another one");
            }
            say_cut_off(&dir);
            crate::webui::run(&dir, a, results, started, (&cwd, home.as_ref(), opened_by))?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(feature = "webui")]
        Command::Point(a) => {
            let from = "the command line";
            let stdin = |what: &str| -> Result<String> {
                let mut t = String::new();
                std::io::Read::read_to_string(&mut std::io::stdin(), &mut t)
                    .with_context(|| format!("cannot read {what} from standard input"))?;
                Ok(t)
            };
            if a.message.as_deref() == Some("-") && a.targets.as_deref() == Some("-") {
                bail!("only one of --message and --targets can read standard input");
            }
            let message = match a.message.as_deref() {
                Some("-") => Some(stdin("the message")?),
                _ => a.message.clone(),
            };
            let targets = match a.targets.as_deref() {
                Some("-") => Some(stdin("the places")?),
                _ => a.targets.clone(),
            };
            let args = serde_json::json!({
                "item": a.item, "file": a.file, "line": a.line, "perspective": a.perspective,
                "targets": targets, "message": message, "project": a.project,
                "status": a.status, "withdraw": a.withdraw,
            });
            let (value, text) = crate::webui::point(&dir, args, from)?;
            emit(f, &value, |_| format!("{text}\n"))?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(not(feature = "webui"))]
        Command::Point(_) => {
            bail!("this tyr was built without the web UI (feature 'webui')")
        }
        #[cfg(not(feature = "webui"))]
        Command::Webui(_) => {
            bail!("this tyr was built without the web UI (feature 'webui')")
        }
        #[cfg(not(feature = "mcp"))]
        Command::Mcp(McpCli { .. }) => {
            bail!("this tyr was built without the MCP server (feature 'mcp')")
        }
        #[cfg(feature = "tui")]
        Command::Tui(TuiCli {
            id,
            query,
            events,
            targets,
            readonly,
            no_mouse,
            mcp,
            mcp_readonly,
            mcp_files,
            port,
        }) => {
            let ws = open(access(readonly))?;
            // Read-only from here (`readonly: true`): its MCP endpoint too.
            let forced = ws.read_only_why().is_some();
            let opened_by = opened_by(forced && !(readonly || mcp_readonly));
            // One argument that is not a path names the item to start on.
            let (item, paths) = match (item_target(&ws, &targets)?, id) {
                (Some(_), Some(_)) => {
                    bail!("give the item as an argument or with --id, not both")
                }
                (Some(t), None) => (Some(t), Vec::new()),
                (None, id) => (id, targets),
            };
            api::report::refuse_left_out(&ws, &paths, &events, "tui")?;
            let view = crate::tui::Start::Browse { events };
            if !mcp {
                return start_tui_in(
                    ws,
                    item.as_deref(),
                    query.as_deref(),
                    &paths,
                    view,
                    no_mouse,
                );
            }
            #[cfg(feature = "mcp-http")]
            {
                let root = ws.project().model.root.clone();
                // Served once the UI is ready to start (its arguments, a terminal), and
                // registered while it runs.
                let serve = move || -> Result<(crate::tui::Link, Box<dyn std::any::Any>)> {
                    let (link, registration) = crate::webui::tui_server(
                        &root,
                        mcp_readonly || readonly || forced,
                        false,
                        mcp_files,
                        port,
                        opened_by,
                    )?;
                    Ok((link, Box::new(registration)))
                };
                start_tui_linked(
                    ws,
                    item.as_deref(),
                    query.as_deref(),
                    &paths,
                    view,
                    no_mouse,
                    Some(Box::new(serve)),
                )
            }
            #[cfg(not(feature = "mcp-http"))]
            {
                let _ = (mcp_files, port, forced, opened_by);
                bail!("this tyr was built without MCP over HTTP (feature 'mcp-http')")
            }
        }
        #[cfg(feature = "tui")]
        Command::Show(ShowCli {
            items,
            tui: true,
            readonly,
            no_mouse,
            ..
        }) => {
            if !matches!(f, Format::Text) {
                bail!("--tui opens the terminal UI: it cannot be combined with --format");
            }
            let ws = open(access(readonly))?;
            let Some(item) = item_target(&ws, &items)? else {
                bail!(
                    "--tui opens one item; give one, or use `tyr tui PATH` for a part of the project"
                );
            };
            let item = &item;
            start_tui(ws, Some(item), None, &[], no_mouse)
        }
        #[cfg(feature = "tui")]
        Command::List(a) if a.tui => {
            tui_text_only(f)?;
            if let Some(p) = &a.project {
                bail!(
                    "{}",
                    tyr_core::hint!(
                        "--tui shows this project's items; open the other project's TUI instead: `tyr --project {} tui`",
                        api::name_word(p)
                    )
                );
            }
            let ws = open(access(a.readonly))?;
            let args = api::list::ListArgs {
                query: a.query,
                types: a.types,
                field: a.field,
                linked_to: a.linked_to,
                // Not part of the query: the first two are given to the terminal UI below,
                // `project` is refused above, and clap refuses the rest beside --tui.
                paths: Vec::new(),
                obsolete: false,
                project: None,
                full: false,
                select: Vec::new(),
                count: false,
                group_by: Vec::new(),
                limit: None,
                offset: None,
                search: None,
                sort: Vec::new(),
            };
            let query = api::list::as_query(&ws, &args)?;
            start_tui_in(
                ws,
                None,
                query.as_deref(),
                &a.paths,
                crate::tui::Start::Tree {
                    // As `tyr list`: also when the query decides about obsolete items.
                    obsolete: a.obsolete
                        || query.as_deref().is_some_and(api::list::mentions_obsolete),
                    side: None,
                },
                a.no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Trace(a) if a.tui => {
            tui_text_only(f)?;
            let ws = open(access(a.readonly))?;
            use crate::tui::app::Side;
            let side = match (a.up, a.down) {
                (true, _) => Some(Side::Up),
                (_, true) => Some(Side::Down),
                _ => None,
            };
            start_tui_in(
                ws,
                Some(&a.item),
                None,
                &[],
                crate::tui::Start::Tree {
                    obsolete: a.obsolete,
                    side,
                },
                a.no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Check(a) if a.tui => {
            tui_text_only(f)?;
            if a.fix {
                bail!(
                    "--tui opens the Check without changing files; fix first with `tyr check --fix`, then open it with `tyr check --tui`"
                );
            }
            let ws = open(access(a.readonly))?;
            let options = crate::tui::check::Options {
                strict: a.strict,
                require_externals: a.require_externals,
                unscanned: a.unscanned,
                coverage: false,
                results: false,
                found: None,
                rules: Vec::new(),
                types: Vec::new(),
            };
            start_tui_in(
                ws,
                None,
                None,
                &a.paths,
                crate::tui::Start::Check(options),
                a.no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Events(a) if a.tui => {
            tui_text_only(f)?;
            let ws = open(access(a.readonly))?;
            let args = api::events::results::ResultsArgs {
                paths: a.paths,
                head: a.head,
            };
            let view = crate::tui::Start::Results(args);
            start_tui_in(ws, None, None, &[], view, a.no_mouse)
        }
        #[cfg(feature = "tui")]
        Command::Coverage(a) if a.tui => {
            tui_text_only(f)?;
            let ws = open(access(a.readonly))?;
            let options = crate::tui::check::Options {
                coverage: true,
                results: false,
                rules: a.rule,
                types: a.types,
                strict: false,
                require_externals: false,
                unscanned: false,
                found: None,
            };
            start_tui_in(
                ws,
                None,
                None,
                &a.paths,
                crate::tui::Start::Check(options),
                a.no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Review(a) if a.tui => {
            tui_text_only(f)?;
            if !a.list && !a.targets.is_empty() {
                let words: Vec<Word> = a.targets.iter().map(|t| api::name_word(t)).collect();
                let words = Word::all(&words);
                bail!(
                    "{}",
                    tyr_core::hint!(
                        "`tyr review {}` marks links reviewed; to open them in the terminal UI, list them: `tyr review --list {} --tui`",
                        words,
                        words
                    )
                );
            }
            let ws = open(access(a.readonly))?;
            for t in &a.targets {
                if !is_path(&ws, t)
                    && ws.resolve_any(t).is_err()
                    && let Some(e) = missing_path(&ws, t)
                {
                    return Err(e);
                }
            }
            // One item is focused, with every link to review; paths limit the tree.
            let (item, paths) = match item_target(&ws, &a.targets)? {
                Some(i) => (Some(i), Vec::new()),
                None => (None, a.targets),
            };
            start_tui_in(
                ws,
                item.as_deref(),
                None,
                &paths,
                crate::tui::Start::Review,
                a.no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Model(a) if a.tui => {
            tui_text_only(f)?;
            let ws = open(access(a.readonly))?;
            start_tui_in(ws, None, None, &[], crate::tui::Start::Model, a.no_mouse)
        }
        #[cfg(feature = "tui")]
        Command::Impact(a) if a.tui => {
            tui_text_only(f)?;
            let ws = open(access(a.readonly))?;
            start_tui_in(
                ws,
                None,
                None,
                &a.paths,
                crate::tui::Start::Impact { base: a.base },
                a.no_mouse,
            )
        }
        #[cfg(not(feature = "tui"))]
        Command::List(cli::ListCli { tui: true, .. })
        | Command::Trace(cli::TraceCli { tui: true, .. })
        | Command::Check(CheckCli { tui: true, .. })
        | Command::Coverage(cli::CoverageCli { tui: true, .. })
        | Command::Review(ReviewCli { tui: true, .. })
        | Command::Impact(ImpactCli { tui: true, .. })
        | Command::Events(cli::EventsCli { tui: true, .. })
        | Command::Model(ModelCli { tui: true, .. }) => {
            bail!("this tyr was built without the terminal UI (feature 'tui')")
        }
        #[cfg(not(feature = "tui"))]
        Command::Tui(TuiCli { .. })
        | Command::Show(ShowCli { tui: true, .. })
        | Command::Doc(DocCli { tui: true, .. }) => {
            bail!("this tyr was built without the terminal UI (feature 'tui')")
        }
        #[cfg(feature = "tui")]
        Command::Doc(DocCli {
            path,
            containing,
            tui: true,
            readonly,
            no_mouse,
            ..
        }) => {
            if !matches!(f, Format::Text) {
                bail!("--tui opens the terminal UI: it cannot be combined with --format");
            }
            let ws = open(access(readonly))?;
            // The item to start on: the one named, else the first of the documents (one an
            // item-less document lists, in that document).
            let (item, file) = match containing.as_slice() {
                [one] => (Some(one.clone()), None),
                [] => {
                    let laid = match &path {
                        Some(p) => laid_in(&ws, p)?,
                        None => (0..ws.project().items.len())
                            .map(|i| ItemRef::local(i).into())
                            .collect(),
                    };
                    // A document without items opens too, when it has a `<tyr-doc>`.
                    let bare = path.as_deref().and_then(|p| {
                        let (_, rel) = tyr_core::api::document::rel_file(&ws, p).ok()?;
                        let d = ws.project().doc(&rel)?;
                        d.tag.is_some().then(|| d.key.clone())
                    });
                    match (laid.first(), bare) {
                        (Some(first), _) => {
                            let file = first.list.map(|k| ws.project().lists[k].file.clone());
                            (Some(ws.item_ref(first.item).id.clone()), file)
                        }
                        (None, Some(key)) => (None, Some(key)),
                        // A Markdown file without items yet opens too, to make items of it.
                        (None, None) if path.as_deref().is_some_and(|p| unitemized(&ws, p)) => {
                            let p = path.as_deref().unwrap_or_default();
                            (None, Some(tyr_core::api::document::rel_file(&ws, p)?.1))
                        }
                        (None, None) => match path.as_deref() {
                            Some(p) if ws.locate(p).is_file() => bail!("{}", no_items(&ws, p)),
                            p => bail!("no items in '{}': no document to open", p.unwrap_or(".")),
                        },
                    }
                }
                _ => bail!("--tui opens one document; give --containing once"),
            };
            start_tui_in(
                ws,
                item.as_deref(),
                None,
                &[],
                crate::tui::Start::Document { file },
                no_mouse,
            )
        }
        #[cfg(feature = "tui")]
        Command::Diff(a) if a.tui => {
            use crate::tui::diff::Versions;
            if a.query.is_some() {
                bail!(
                    "the terminal UI does not show a diff limited by a query yet; leave --tui \
                     out, or the query"
                );
            }
            let ws = open(Access::ReadWrite)?;
            let versions = match (a.commit, a.base, a.head) {
                (Some(c), _, _) => Some(Versions::Commit(c)),
                (None, None, None) => None,
                (None, base, head) => Some(Versions::Range {
                    // The last commit, as `tyr diff` without --base.
                    base: match base {
                        Some(b) => b,
                        None => ws.vcs()?.head().to_string(),
                    },
                    head,
                }),
            };
            log_tui(ws, &a.targets, versions, &a.opts, true)
        }
        #[cfg(feature = "tui")]
        Command::Log(a) if a.tui => {
            let ws = open(Access::ReadWrite)?;
            log_tui(ws, &a.targets, None, &a.opts, false)
        }
        #[cfg(not(feature = "tui"))]
        Command::Log(a) if a.tui => {
            bail!("this tyr was built without the terminal UI (feature 'tui')")
        }
        #[cfg(not(feature = "tui"))]
        Command::Diff(a) if a.tui => {
            bail!("this tyr was built without the terminal UI (feature 'tui')")
        }
        Command::Model(ModelCli {
            replace,
            with,
            content,
            check,
            from,
            expected,
            // What to show: clap refuses them beside a change.
            schema: _,
            raw: _,
            tui: _,
            // Refused beside a change (`for_the_ui`).
            readonly: _,
            no_mouse: _,
        }) if replace.is_some() || content.is_some() || from.is_some() || check => {
            if write {
                refuse(&read_only)?;
            }
            // Standard input is read before the write lock is taken.
            let content = text_or_stdin(content, "the model")?;
            let edits = match from.as_deref() {
                None => Vec::new(),
                Some(from) => read_json_list(from)?,
            };
            let _lock = match Model::find_plain(&dir) {
                Ok(m) if write => Some(write_lock(m.parent().unwrap_or(&dir))?),
                _ => None,
            };
            let r = api::edit_model::run(
                at,
                &config::locations(),
                &api::edit_model::EditModelArgs {
                    replace,
                    with,
                    content,
                    edits,
                    check,
                    expected,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Model(ModelCli { raw: true, .. }) => {
            let raw = api::edit_model::raw(at)?;
            emit(f, &raw, |_| raw.text.clone())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Model(ModelCli { schema: true, .. }) => {
            // JSON either way: the schema is the content.
            let v = tyr_core::model::file_schema();
            out(&format!("{}\n", serde_json::to_string_pretty(&v)?))?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Model(ModelCli { schema: false, .. }) => {
            let m = api::edit_model::model(at)?;
            emit(f, &m.to_json(), |_| m.describe())?;
            Ok(ExitCode::SUCCESS)
        }
        Command::Schema(SchemaCli { operation }) => {
            let v = api::ops::describe(operation.as_deref())?;
            // JSON either way: the schemas are the content.
            out(&format!("{}\n", serde_json::to_string_pretty(&v)?))?;
            Ok(ExitCode::SUCCESS)
        }
        cmd => {
            // Refused before the project is read.
            let report_to = match &cmd {
                Command::Report(a) => a.out.as_deref(),
                _ => None,
            };
            let report_to = report_to
                .map(|out| OutFile::new(out, &started, given))
                .transpose()?;
            // A command that writes holds the project's write lock from before it reads the
            // project until it is done writing (ADR 0022), so no other writer comes in
            // between; what it reads from standard input is read before.
            let mut lock = if write {
                stdin_first(&cmd, &dir)?;
                let root = Model::find(&dir)?;
                Some(write_lock(root.parent().unwrap_or(&dir))?)
            } else {
                None
            };
            // Only a write's phases are traced.
            let opening = lock.as_ref().map(|_| tyr_core::lock::span("open"));
            let mut ws = match lock {
                Some(_) => open_for(Access::ReadWrite, true)?,
                None => match open(Access::ReadWrite) {
                    // Where projects are needs no definitions of a missing one.
                    Err(e) if matches!(cmd, Command::Projects(_)) => {
                        let e = e.downcast::<tyr_core::Error>()?;
                        let Command::Projects(ProjectsCli { all, .. }) = cmd else {
                            unreachable!()
                        };
                        let r = api::projects::without_the_needed(
                            &dir,
                            &config::locations(),
                            &api::projects::ProjectsArgs { all },
                            e,
                        )?;
                        emit(f, &r, |s| r.text(s))?;
                        return Ok(ExitCode::SUCCESS);
                    }
                    ws => ws?,
                },
            };
            drop(opening);
            let _op = lock.as_ref().map(|_| tyr_core::lock::span("op"));
            let offered = lock.as_ref().map(|_| ws.offer_parses());
            let result = run_project(&mut ws, cmd, f, report_to, &mut lock);
            drop(offered);
            // The output is written and the write lock goes as before; the workspace's memory
            // the system takes back as the process ends, at once, where freeing it piece by
            // piece took tens of milliseconds for a project of many thousand items.
            std::mem::forget(ws);
            result
        }
    }
}

/// The registry operation a command runs, with the arguments [`Operation::writes`] reads;
/// `None` for a command that is no operation (`projects add` and `remove` change the
/// user's registry, not a project). A `--tui` form opens the terminal UI in its own arm,
/// which takes the lock for each write it makes.
///
/// [`Operation::writes`]: tyr_core::api::ops::Operation::writes
fn operation(cmd: &Command) -> Option<(&'static str, serde_json::Value)> {
    let none = serde_json::json!({});
    Some(match cmd {
        Command::Init(_) => ("init", none),
        Command::Check(c) => (if c.fix { "assign_ids" } else { "check" }, none),
        Command::Info(_) => ("info", none),
        Command::Coverage(_) => ("coverage", none),
        Command::KnownGaps(a) => (
            "known_gaps",
            serde_json::json!({"add": a.add, "check": a.check}),
        ),
        Command::Events(_) => ("events", none),
        Command::Report(_) => ("report", none),
        Command::List(_) => ("list", none),
        Command::Show(_) => ("show", none),
        Command::Doc(d) => {
            let edits = d.replace.is_some()
                || d.add.is_some()
                || d.move_section.is_some()
                || d.from.is_some();
            (if edits { "edit_doc" } else { "doc" }, none)
        }
        Command::Trace(_) => ("trace", none),
        Command::Impact(_) => ("impact", none),
        Command::Projects(p) if p.action.is_some() => return None,
        Command::Projects(_) => ("projects", none),
        Command::Log(_) => ("log", none),
        Command::Diff(_) => ("diff", none),
        Command::Create(c) => ("create", serde_json::json!({"check": c.check})),
        Command::Link(_) => ("link", none),
        Command::Ref(r) => ("ref", serde_json::json!({"check": r.check})),
        Command::Unlink(_) => ("unlink", none),
        Command::Set(s) => ("set", serde_json::json!({"check": s.check})),
        Command::Delete(_) => ("delete", none),
        Command::Move(_) => ("move", none),
        Command::Obsolete(_) => ("obsolete", none),
        Command::Review(r) => (
            "review",
            serde_json::json!({"list": r.list, "items": r.targets, "group": r.group, "undo": r.undo}),
        ),
        Command::Model(m) => {
            let edits = m.replace.is_some() || m.content.is_some() || m.from.is_some();
            match edits || m.check {
                true => ("edit_model", serde_json::json!({"check": m.check})),
                false => ("model", none),
            }
        }
        Command::Pins(_) => ("pins", none),
        Command::Pin(_) => ("pin", none),
        Command::Unpin(_) => ("unpin", none),
        // `tyr edit` is no operation: the person writes the file in `$EDITOR`, and no lock
        // is held while tyr waits for them (SW-CLI-18).
        Command::Edit(_)
        | Command::Schema(_)
        | Command::Tui(_)
        | Command::Webui(_)
        | Command::Mcp(_)
        | Command::Point(_)
        | Command::Config(_)
        | Command::Completions(_)
        | Command::Guide
        | Command::SelfTest(_) => return None,
    })
}

/// Whether a command changes files, and so takes the write lock: as the registry decides
/// for its operation (SW-ARCH-4), so that the command line agrees with every other front end.
/// A `create` told no place to write to only prints its item.
fn writes(cmd: &Command) -> bool {
    let printed = matches!(cmd, Command::Create(a)
        if a.file.is_none() && a.after.is_none() && a.before.is_none() && a.from.is_none()
            && a.like.is_none());
    !printed
        && operation(cmd).is_some_and(|(name, args)| {
            tyr_core::api::ops::find(name).is_ok_and(|op| op.writes(&args))
        })
}

/// The parts `--only` names.
fn diff_parts(only: &[String]) -> Result<Vec<api::diff::Part>> {
    only.iter()
        .map(|p| api::diff::Part::parse(p).map_err(|e| anyhow::anyhow!(e)))
        .collect()
}

/// How diffs are written, from the options `tyr diff` and `tyr log -p` share. `width` is
/// the terminal's, when the output goes to one.
fn diff_text<'a>(
    opts: &cli::DiffOpts,
    width: Option<usize>,
    styles: &'a Styles,
) -> difftext::DiffText<'a> {
    // Without colour, removed and added words need marks to be told apart.
    let coloured = anstream::AutoStream::choice(&std::io::stdout()) != anstream::ColorChoice::Never;
    difftext::DiffText {
        layout: match opts.style.unwrap_or(DiffStyle::Unified) {
            DiffStyle::Unified => difftext::Layout::Unified,
            DiffStyle::SideBySide => difftext::Layout::SideBySide,
            DiffStyle::Words => difftext::Layout::Words,
        },
        width: width.unwrap_or(160),
        marks: !coloured,
        styles,
    }
}

/// How `tyr show` shows the item's text: as written with --plain or when the output is not
/// a terminal, else rendered as the TUI does (which needs the TUI built in).
fn show_mode(plain: bool, rendered: bool) -> Result<crate::render::TextMode> {
    use crate::render::TextMode;
    use std::io::IsTerminal;
    if plain {
        return Ok(TextMode::Plain);
    }
    if cfg!(not(feature = "tui")) {
        if rendered {
            bail!(
                "this tyr was built without the terminal UI (feature 'tui'), which renders text; use --plain"
            );
        }
        return Ok(TextMode::Plain);
    }
    if !rendered && !std::io::stdout().is_terminal() {
        return Ok(TextMode::Plain);
    }
    let width = crate::render::terminal_width().unwrap_or(80).min(120);
    Ok(TextMode::Rendered { width })
}

/// `tyr doc --containing ITEM…`: the documents holding the items, each once, in path order
/// (this project's first, then each external project's).
fn documents_containing(ws: &Workspace, items: &[String]) -> Result<crate::render::DocList> {
    let snap = ws.snapshot();
    let w = snap.world();
    let mut docs: Vec<(usize, api::document::DocCount)> = Vec::new();
    for item in items {
        let r = ws.resolve_any(item)?;
        let it = w.item(r);
        if docs
            .iter()
            .any(|(p, d)| *p == r.project && d.file == it.file)
        {
            continue;
        }
        let Some(m) = w.member(r.project) else {
            bail!("the project of {item} is not available");
        };
        if let Some(mut d) = api::document::document_of(m.project, &it.file) {
            d.project = ws.summary_ref(r).project;
            docs.push((r.project, d));
        }
    }
    docs.sort_by(|a, b| (a.0, &a.1.file).cmp(&(b.0, &b.1.file)));
    let documents: Vec<_> = docs.into_iter().map(|(_, d)| d).collect();
    // The documents of this project that refer to the items, not listed above.
    let mut referring: Vec<api::document::DocCount> = Vec::new();
    let mut names = Vec::new();
    for item in items {
        let r = ws.resolve_any(item)?;
        names.push(
            ws.summary_ref(r)
                .key
                .unwrap_or_else(|| ws.summary_ref(r).short_id),
        );
        for x in tyr_core::refs::referrers(&w, r) {
            let listed = documents
                .iter()
                .any(|d| d.project.is_none() && d.file == x.file)
                || referring.iter().any(|d| d.file == x.file);
            if !listed && let Some(d) = api::document::document_of(ws.project(), &x.file) {
                referring.push(d);
            }
        }
    }
    referring.sort_by(|a, b| a.file.cmp(&b.file));
    Ok(crate::render::DocList {
        scope: "./".into(),
        items: documents.iter().map(|d| d.items).sum(),
        documents,
        referring,
        named: names.join(", "),
    })
}

/// An item to show by layout: written in its file, or shown by a `<tyr-list>` (by its index
/// in the project's lists).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Laid {
    item: ItemRef,
    list: Option<usize>,
}

impl From<ItemRef> for Laid {
    fn from(item: ItemRef) -> Laid {
        Laid { item, list: None }
    }
}

/// The items of the files `arg` names, with the items their lists show where each list's
/// reference is written, in file order.
fn laid_in(ws: &Workspace, arg: &str) -> tyr_core::Result<Vec<Laid>> {
    let scope = api::scope::Scope::resolve(ws, &[arg.to_string()])?;
    let p = ws.project();
    let snap = ws.snapshot();
    let w = snap.world();
    let mut v: Vec<((String, usize), Laid)> = p
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| scope.contains(&it.file))
        .map(|(i, it)| ((it.file.clone(), it.line), ItemRef::local(i).into()))
        .collect();
    for r in p
        .refs
        .iter()
        // The lists in the text outside items, as the document view shows them.
        .filter(|r| r.list.is_some_and(|k| p.lists[k].item.is_none()) && scope.contains(&r.file))
    {
        if let tyr_core::refs::Target::Found { item, .. } = tyr_core::refs::target(&w, r) {
            v.push(((r.file.clone(), r.line), Laid { item, list: r.list }));
        }
    }
    // And the items their queries find, in the query's order.
    for q in p
        .queries
        .iter()
        .filter(|q| q.valid && p.lists[q.list].item.is_none() && scope.contains(&q.file))
    {
        for item in tyr_core::refs::query_rows(&w, 0, &q.spec).unwrap_or_default() {
            v.push((
                (q.file.clone(), q.line),
                Laid {
                    item,
                    list: Some(q.list),
                },
            ));
        }
    }
    v.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(v.into_iter().map(|(_, l)| l).collect())
}

/// The local items in the files a path argument covers, in the order of the scan.
fn items_in(ws: &Workspace, arg: &str) -> tyr_core::Result<Vec<ItemRef>> {
    let scope = api::scope::Scope::resolve(ws, &[arg.to_string()])?;
    Ok(ws
        .project()
        .items
        .iter()
        .enumerate()
        .filter(|(_, it)| scope.contains(&it.file))
        .map(|(i, _)| ItemRef::local(i))
        .collect())
}

/// Print `refs` as `tyr show --use-layout` does (and `tyr doc FILE`).
fn show_by_layout(
    ws: &Workspace,
    refs: &[Laid],
    f: Format,
    mode: crate::render::TextMode,
    doc: Option<&tyr_core::scan::Document>,
) -> Result<()> {
    // Rendered, names and fixed values read as the model shows them (ADR 0037).
    let rendered =
        matches!(f, Format::Text) && matches!(mode, crate::render::TextMode::Rendered { .. });
    let laid = layout_items(ws, refs, rendered)?;
    // A document shown whole: its own id, layout and fields first.
    let about = doc.map(|d| {
        serde_json::json!({
            "id": d.raw_id.as_ref().map(|_| d.id.clone()),
            "layout": d.tag.as_ref().and_then(|t| t.layout.clone()),
            "fields": d.fields,
        })
    });
    match f {
        Format::Html => return Err(only_reports_are_html()),
        Format::Json => {
            let mut v = serde_json::json!({ "items": laid });
            if let Some(a) = about {
                for k in ["id", "layout", "fields"] {
                    let empty = a[k].is_null() || a[k].as_object().is_some_and(|o| o.is_empty());
                    if !empty {
                        v[k] = a[k].clone();
                    }
                }
            }
            out(&format!("{}\n", serde_json::to_string_pretty(&v)?))?
        }
        Format::Text => {
            let s = Styles {
                color: true,
                tools: false,
            };
            let width = crate::render::terminal_width().unwrap_or(80);
            let mut text = String::new();
            if let Some(d) = doc {
                let line = match rendered {
                    true => crate::render::doc_about_shown(d, &ws.project().model),
                    false => crate::render::doc_about(d),
                };
                if !line.is_empty() {
                    text.push_str(&s.dim(&line));
                    text.push_str(if laid.is_empty() { "\n" } else { "\n\n" });
                }
            }
            if laid.is_empty() {
                text.push_str(&s.dim("no items\n"));
            } else {
                text.push_str(&crate::render::layout_text(&laid, &s, mode, width));
            }
            out(&text)?;
        }
    }
    Ok(())
}

/// The items `refs` as `tyr show --use-layout` shows them: each by the layout of its file
/// (read once per file).
fn layout_items(
    ws: &Workspace,
    refs: &[Laid],
    rendered: bool,
) -> Result<Vec<crate::render::LayoutItem>> {
    use std::collections::HashMap;
    use tyr_core::api::document::{Page, lay_item, lay_item_shown, layout_of_file};
    let snap = ws.snapshot();
    let w = snap.world();
    let mut layouts: HashMap<(usize, String), tyr_core::model::LayoutChoice> = HashMap::new();
    let mut laid = Vec::new();
    for &Laid { item: r, list } in refs {
        let it = w.item(r);
        let Some(m) = w.member(r.project) else {
            bail!("the project of {} is not available", it.id);
        };
        // An item a list shows takes the list's layout, else its document's.
        let list = list.map(|k| &ws.project().lists[k]);
        let (k, file) = match list {
            Some(l) => (0, l.file.clone()),
            None => (r.project, it.file.clone()),
        };
        let key = (k, file.clone());
        if !layouts.contains_key(&key) {
            let project = w.member(k).map_or(m.project, |x| x.project);
            layouts.insert(key.clone(), layout_of_file(project, &file)?);
        }
        let choice = &tyr_core::api::document::listed_layout(
            &ws.project().model,
            list.and_then(|l| l.layout.as_deref()),
            &layouts[&key],
        );
        // The page chooses the layout; the item's own project says what its values are and
        // how they are named (ADR 0070).
        let model = &m.project.model;
        let page = Page {
            model: match list {
                Some(_) => &ws.project().model,
                None => model,
            },
            choice,
        };
        let summary = ws.summary_ref(r);
        let mut l = match rendered {
            true => lay_item_shown(page, &w, r),
            false => lay_item(page, &w, r),
        };
        if l.margin_id {
            l.left = vec![summary.short_id.clone().into()];
        }
        laid.push(crate::render::LayoutItem {
            summary,
            layout: choice.describe(),
            left: l.left,
            right: l.right,
            before: shown_names(model, &it.item_type, l.before, rendered),
            after: shown_names(model, &it.item_type, l.after, rendered),
            text: it.data.clone(),
            display: tyr_core::refs::display_item(&w, r),
            listed_in: list.map(|l| l.file.clone()),
        });
    }
    Ok(laid)
}

/// Values by name as `tyr show --use-layout` shows them; `rendered`, named as the model
/// shows names (ADR 0037).
fn shown_names(
    model: &tyr_core::model::Model,
    item_type: &str,
    values: Vec<(String, serde_json::Value)>,
    rendered: bool,
) -> Vec<crate::render::NamedValue> {
    (values.into_iter())
        .map(|(n, v)| match rendered {
            true => (model.field_name(item_type, &n).into_owned(), v).into(),
            false => (n, v).into(),
        })
        .collect()
}

/// The item the arguments of `tyr log`, `tyr diff` and `tyr tui` name: one argument that
/// is not an existing path and has no glob character. Whether such an item exists is for
/// the caller to check (`tyr diff` also finds items that are gone), except for one that
/// reads like a path: it is an error, as a path that is not there, unless an item matches.
fn item_target(ws: &Workspace, targets: &[String]) -> Result<Option<String>> {
    match targets {
        [t] if !is_path(ws, t) => {
            // `PROJECT:PATH` names a project's document.
            let other = (t.rsplit_once(':'))
                .is_some_and(|(p, _)| matches!(ws.project_index(p), Ok(Some(_))));
            if !other
                && ws.resolve_any(t).is_err()
                && let Some(e) = missing_path(ws, t)
            {
                return Err(e);
            }
            Ok(Some(t.clone()))
        }
        _ => Ok(None),
    }
}

/// For an `ITEM|PATH` argument that is neither, but reads like a path (with a separator,
/// starting with `.` or `~`, or with the extension of a file type the model reads): the
/// error that says so, naming where a relative path is looked up.
fn missing_path(ws: &Workspace, arg: &str) -> Option<anyhow::Error> {
    let path = std::path::Path::new(arg);
    let looks = arg.contains(['/', '\\'])
        || arg.starts_with(['.', '~'])
        || ws.project().model.file_type_for(path).is_some();
    if !looks {
        return None;
    }
    let base = if path.is_absolute() {
        String::new()
    } else {
        format!(" ({})", api::scope::relative_to(&ws.bases()))
    };
    Some(anyhow::anyhow!(
        "no file or directory '{arg}'{base}, and no item matches it"
    ))
}

/// Whether an `ITEM|PATH` argument is a path: it has a glob character or exists (relative
/// to the current directory). Anything else is an item reference.
fn is_path(ws: &Workspace, arg: &str) -> bool {
    arg.contains(['*', '?', '[', '{']) || ws.locate(arg).exists()
}

/// Open the TUI's Log perspective (`tyr diff --tui`, `tyr log --tui`): the log of one
/// item, or of all items in the paths given, with `versions` compared and selected, else
/// the newest row. With `explain`, an item with no uncommitted change shows its last
/// commit with a note.
#[cfg(feature = "tui")]
fn log_tui(
    ws: Workspace,
    targets: &[String],
    versions: Option<crate::tui::diff::Versions>,
    opts: &crate::cli::DiffOpts,
    explain: bool,
) -> Result<ExitCode> {
    use crate::tui::diff::{DiffView, Parts, Versions};
    let item = item_target(&ws, targets)?;
    let paths = if item.is_some() {
        Vec::new()
    } else {
        query_hint(&ws, targets, Asks::Changes)?;
        targets.to_vec()
    };
    let match_rows = versions.is_some() || explain;
    let mut v = DiffView::new(item.clone(), versions.unwrap_or(Versions::WorkingTree));
    v.fields = opts.fields.clone();
    v.context = opts.context;
    v.ignore_whitespace = opts.ignore_whitespace;
    v.side_by_side = match opts.style {
        None => None,
        Some(DiffStyle::SideBySide) => Some(true),
        Some(DiffStyle::Unified | DiffStyle::Words) => Some(false),
    };
    v.words = opts.style == Some(DiffStyle::Words);
    if !opts.only.is_empty() {
        let has = |p: &str| opts.only.iter().any(|o| o == p);
        v.show = Parts {
            fields: has("fields") || !v.fields.is_empty(),
            links: has("links"),
            text: has("text"),
        };
    } else if !v.fields.is_empty() {
        v.show = Parts {
            fields: true,
            links: false,
            text: false,
        };
    }
    // Start on the item when the project still has it.
    let focus = item.filter(|i| ws.resolve_any(i).is_ok());
    crate::tui::run(
        ws,
        focus.as_deref(),
        None,
        &paths,
        crate::tui::Start::Log {
            diff: Box::new(v),
            match_rows,
            explain,
        },
        tui_mouse(false),
    )?;
    Ok(ExitCode::SUCCESS)
}

/// Whether a command that can write has `--readonly` or `--no-mouse` without `--tui`: clap
/// lets them by beside a flag that conflicts with `--tui`, though they require it, and the
/// files would be written all the same.
fn for_the_ui(cmd: &Command) -> bool {
    let (tui, readonly, no_mouse) = match cmd {
        Command::Check(a) => (a.tui, a.readonly, a.no_mouse),
        Command::Doc(a) => (a.tui, a.readonly, a.no_mouse),
        Command::Model(a) => (a.tui, a.readonly, a.no_mouse),
        Command::Review(a) => (a.tui, a.readonly, a.no_mouse),
        _ => return false,
    };
    !tui && (readonly || no_mouse)
}

/// Why a command with a flag it would not look at is refused: one that says what `doc` shows
/// beside a change, `model --expected` without the change it is for, and the marks of Markdown
/// for a page. `given` is what `--format` says.
fn ignored(cmd: &Command, given: Option<Format>) -> Option<&'static str> {
    match cmd {
        Command::Report(a) => {
            let ending = a.out.as_deref().and_then(out_file::by_ending);
            let page = ending.or(given) == Some(Format::Html);
            (page && a.diff_marks == "markdown").then_some(
                "--diff-marks markdown is for a report in Markdown; HTML marks with <del> and <ins>: leave it out",
            )
        }
        Command::Doc(a) => {
            let edits = a.replace.is_some()
                || a.add.is_some()
                || a.move_section.is_some()
                || a.from.is_some();
            let shows = a.all || a.plain || a.rendered || !a.containing.is_empty();
            (edits && shows).then_some(
                "--all, --plain, --rendered and --containing choose what is shown; this command changes files: leave them out",
            )
        }
        Command::Model(a) => {
            let changes = a.replace.is_some() || a.content.is_some() || a.from.is_some();
            // `--check` alone looks whether the file is the one read.
            (a.expected.is_some() && !changes && !a.check).then_some(
                "--expected goes with a change (--replace, --content or --from) or --check; this command changes nothing: leave it out",
            )
        }
        _ => None,
    }
}

/// `--tui` shows text in the terminal: it cannot be combined with `--format json`.
#[cfg(feature = "tui")]
fn tui_text_only(f: Format) -> Result<()> {
    if !matches!(f, Format::Text) {
        bail!("--tui opens the terminal UI: it cannot be combined with --format");
    }
    Ok(())
}

/// Whether the TUI starts with the mouse on: not with --no-mouse, else as tyr-config.yml
/// says (on by default).
#[cfg(feature = "tui")]
fn tui_mouse(no_mouse: bool) -> bool {
    !no_mouse && config::load().map_or(true, |(c, _)| c.tui.mouse())
}

/// The command line `args` (after `tyr`) as words to run in another directory: without
/// `--project ID` and `-C DIR`, each word quoted for a shell where it needs it.
fn command_elsewhere(args: &[String]) -> Word {
    let mut out: Vec<Word> = Vec::new();
    let args = with_queries(args.iter().cloned());
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--project" | "-C" => {
                it.next();
            }
            // `-CDIR` is left as it is: a value such as `--title -Cold` would look the same.
            _ if a.starts_with("--project=") => {}
            "--" => {
                out.push("--".into());
                out.extend(it.by_ref().map(|w| shell_word(w)));
            }
            _ => push_word(&mut out, a),
        }
    }
    Word::all(&out)
}

/// `w` as one word for a shell: as it is, or in quotes.
fn shell_word(w: &str) -> Word {
    shell::word(w, |w| shell::single_quoted(w, "-_./:=,+@%"))
}

/// `w` after the words `out`: with `=` behind the flag before it where it has no form by itself.
fn push_word(out: &mut Vec<Word>, w: &str) {
    let word = shell_word(w);
    let last = out.last().and_then(Word::text);
    let flag = last.filter(|f| f.len() > 2 && f.starts_with("--") && !f.contains('='));
    let joined =
        (flag.filter(|_| word.text().is_none())).map(|f| shell::joined(f, w, str::to_string));
    match joined {
        Some(joined) => *out.last_mut().expect("the flag") = joined,
        None => out.push(word),
    }
}

/// `args`, each query as a command shown holds it ([`shell::query`]).
fn with_queries(args: impl Iterator<Item = String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for a in args {
        let after = matches!(out.last().map(String::as_str), Some("-q" | "--query"));
        out.push(match a.strip_prefix("--query=") {
            _ if after => shell::query(&a).into_owned(),
            Some(q) => format!("--query={}", shell::query(q)),
            None => a,
        });
    }
    out
}

/// The command line this tyr was started with; lossy: a path that is no Unicode is one here too.
fn as_given() -> Word {
    let args = std::env::args_os().skip(1);
    let args = with_queries(args.map(|a| a.to_string_lossy().into_owned()));
    let mut given: Vec<Word> = Vec::new();
    args.iter().for_each(|a| push_word(&mut given, a));
    tyr_core::words!("tyr {}", Word::all(&given))
}

/// Read-only when asked for, else read-write.
#[cfg(feature = "tui")]
fn access(readonly: bool) -> Access {
    if readonly {
        Access::ReadOnly
    } else {
        Access::ReadWrite
    }
}

/// Open the terminal UI, on `item` when given. A reference that names no item is an
/// ordinary error, reported before the UI takes over the terminal.
#[cfg(feature = "tui")]
fn start_tui(
    ws: Workspace,
    item: Option<&str>,
    query: Option<&str>,
    paths: &[String],
    no_mouse: bool,
) -> Result<ExitCode> {
    start_tui_in(
        ws,
        item,
        query,
        paths,
        crate::tui::Start::Browse { events: Vec::new() },
        no_mouse,
    )
}

/// Start the terminal UI on `item` (checked first, for a plain error), in `view`.
#[cfg(feature = "tui")]
fn start_tui_in(
    ws: Workspace,
    item: Option<&str>,
    query: Option<&str>,
    paths: &[String],
    view: crate::tui::Start,
    no_mouse: bool,
) -> Result<ExitCode> {
    start_tui_linked(ws, item, query, paths, view, no_mouse, None)
}

/// Start the MCP server beside the terminal UI (`tyr tui --mcp`): its line to the UI, and
/// what to keep while the UI runs (its registration).
#[cfg(feature = "tui")]
type Serve = Box<dyn FnOnce() -> Result<(crate::tui::Link, Box<dyn std::any::Any>)>>;

/// [`start_tui_in`], with the MCP server it runs (`tyr tui --mcp`).
#[cfg(feature = "tui")]
fn start_tui_linked(
    ws: Workspace,
    item: Option<&str>,
    query: Option<&str>,
    paths: &[String],
    view: crate::tui::Start,
    no_mouse: bool,
    serve: Option<Serve>,
) -> Result<ExitCode> {
    if let Some(t) = item
        && let Err(e) = ws.resolve_any(t)
    {
        return Err(match e.kind {
            tyr_core::ErrorKind::NotFound => {
                tyr_core::err!(NotFound, "no item, file or directory '{t}'{}", e.near_key())
            }
            _ => e,
        }
        .into());
    }
    query_hint(&ws, paths, Asks::Query)?;
    let app = crate::tui::prepare(ws, item, query, paths, view, tui_mouse(no_mouse))?;
    let (link, _registration) = match serve {
        Some(serve) => {
            let (link, registration) = serve()?;
            (Some(link), Some(registration))
        }
        None => (None, None),
    };
    crate::tui::show(app, link)?;
    Ok(ExitCode::SUCCESS)
}

/// What `tyr check` says on standard error after its report, a line for each thing: of the
/// state the project is in, not of its files, so that the report stays the same for the same
/// files. Of a merge only below a report as text (`f`).
fn beside_a_check(ws: &Workspace, f: Format) -> Vec<String> {
    let mut out = Vec::new();
    let project = ws.project();
    out.extend(cut_off::left(&project.model.root));
    if f != Format::Text {
        return out;
    }
    let last = tyr_core::api::merge::of_the_last(ws);
    let keeps_all = last.as_ref().is_none_or(|n| n.keeps_all());
    let lost = last.map_or(Vec::new(), |n| n.warnings());
    if keeps_all && !project.in_conflict() && tyr_core::vcs::merging(&project.model) {
        out.push(
            "hint: before you commit this merge: `tyr diff --base HEAD` shows what it changes in \
             this branch, `tyr diff --base MERGE_HEAD` in the other one; look for values, links \
             and items that are gone"
                .to_string(),
        );
    }
    out.extend(lost);
    out
}

/// Run `cmd` in `ws`; `lock` is the write lock it holds, when it writes, which a command
/// that goes on to wait for the user (`create --edit`) releases first. `report_to` is where a
/// report goes instead of the output.
fn run_project(
    ws: &mut Workspace,
    cmd: Command,
    f: Format,
    report_to: Option<OutFile>,
    lock: &mut Option<tyr_core::lock::WriteLock>,
) -> Result<ExitCode> {
    use api::*;
    match cmd {
        Command::Check(CheckCli {
            fix,
            strict,
            require_externals,
            unscanned,
            summary,
            errors,
            stamp,
            paths,
            // Only for the terminal UI, which ran above; a write refuses the last two
            // (`for_the_ui`).
            tui: _,
            readonly: _,
            no_mouse: _,
        }) => {
            query_hint(ws, &paths, Asks::Nothing)?;
            let r = check::run(
                ws,
                &check::CheckArgs {
                    fix,
                    strict,
                    paths,
                    require_externals,
                    unscanned,
                    summary,
                    errors,
                    stamp,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
            for line in beside_a_check(ws, f) {
                eprintln!("{line}");
            }
            return Ok(if r.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
        Command::Projects(ProjectsCli { all, .. }) => {
            let r = projects::run(ws, &projects::ProjectsArgs { all })?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Doc(DocCli {
            path,
            replace,
            with,
            add,
            before,
            after,
            from,
            under,
            move_section,
            to,
            expected,
            line,
            // How to show documents: refused beside a change (`ignored`, or by clap).
            containing: _,
            tree: _,
            all: _,
            plain: _,
            rendered: _,
            outline: _,
            item_text: _,
            from_line: _,
            // Only for the terminal UI, which ran above; a write refuses the last two
            // (`for_the_ui`).
            tui: _,
            readonly: _,
            no_mouse: _,
        }) if replace.is_some() || add.is_some() || from.is_some() || move_section.is_some() => {
            let args = api::document::EditDocArgs {
                file: path,
                replace,
                with,
                add,
                before,
                after,
                under,
                move_section,
                to,
                expected,
                line,
                edits: match from.as_deref() {
                    None => Vec::new(),
                    Some(from) => read_json_list(from)?,
                },
            };
            let r = api::document::run_edit_doc(ws, &args)?;
            emit(f, &r, |s| r.text(s))?;
        }
        // Here, not in clap: a group more for it takes stack from every command line.
        Command::Doc(DocCli { line: Some(_), .. }) => bail!(tyr_core::err!(
            InvalidInput,
            "--line goes with --replace, --add or --move"
        )),
        Command::Doc(DocCli {
            path: Some(file),
            outline,
            item_text,
            from_line,
            ..
        }) if outline || item_text || from_line.is_some() => {
            let r = api::document::run_doc(
                ws,
                &api::document::DocArgs {
                    file: Some(file),
                    item_text,
                    from_line,
                    ..Default::default()
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Doc(DocCli {
            outline,
            item_text,
            from_line,
            ..
        }) if outline || item_text || from_line.is_some() => {
            bail!("--outline, --item-text and --from-line show one file; give its path");
        }
        Command::Doc(DocCli {
            path,
            containing,
            tree,
            plain,
            rendered,
            all,
            ..
        }) => {
            if !containing.is_empty() {
                let r = documents_containing(ws, &containing)?;
                emit(f, &r, |s| if tree { r.tree_text(s) } else { r.text(s) })?;
                return Ok(ExitCode::SUCCESS);
            }
            let one_file = path
                .as_deref()
                .is_some_and(|p| !p.contains(['*', '?', '[', '{']) && ws.locate(p).is_file());
            if let (true, Some(p)) = (one_file, &path) {
                if tree {
                    bail!("--tree shows the documents of a directory; '{p}' is a file");
                }
                let refs = laid_in(ws, p)?;
                let doc = tyr_core::api::document::rel_file(ws, p)
                    .ok()
                    .and_then(|(_, rel)| ws.project().doc(&rel).cloned());
                // A document without items still has its own id, layout and fields.
                if refs.is_empty() && doc.as_ref().is_none_or(|d| d.tag.is_none()) {
                    // A Markdown file without items: its prose, rendered on a terminal, and
                    // how to make items where an item type may be.
                    if !unitemized(ws, p) {
                        bail!("{}", no_items(ws, p));
                    }
                    let r = api::document::run_doc(
                        ws,
                        &api::document::DocArgs {
                            file: Some(p.clone()),
                            ..Default::default()
                        },
                    )?;
                    let mode = show_mode(plain, rendered)?;
                    let snap = ws.snapshot();
                    let w = snap.world();
                    let shown = |t: &str| tyr_core::refs::display_in(&w, 0, t);
                    emit(f, &r, |s| crate::render::prose_text(&r, s, mode, &shown))?;
                    if matches!(f, Format::Text) && makeable(ws, p) {
                        let s = Styles {
                            color: true,
                            tools: false,
                        };
                        out(&format!(
                            "\n{}\n",
                            s.dim(&tyr_core::hint!(
                                "no items yet: make one of its text with `tyr create TYPE {} --prose TEXT`",
                                shell_word(p)
                            ))
                        ))?;
                    }
                    return Ok(ExitCode::SUCCESS);
                }
                show_by_layout(ws, &refs, f, show_mode(plain, rendered)?, doc.as_ref())?;
                if matches!(f, Format::Text) {
                    // The layout view leaves out headings and prose: say where they are.
                    let s = Styles {
                        color: true,
                        tools: false,
                    };
                    let arg = shell_word(p);
                    out(&format!(
                        "\n{}\n",
                        s.dim(&tyr_core::hint!(
                            "`tyr doc {} --outline` shows the headings and prose too",
                            arg
                        ))
                    ))?;
                }
                return Ok(ExitCode::SUCCESS);
            }
            let paths: Vec<String> = path.into_iter().collect();
            let scope = api::scope::Scope::resolve(ws, &paths)?;
            let label = scope
                .labels()
                .first()
                .cloned()
                .unwrap_or_else(|| "./".into());
            let mut docs = api::document::documents(ws.project(), &scope);
            if all {
                docs = api::document::with_unitemized(ws.project(), docs);
                docs.retain(|d| scope.contains(&d.file));
            }
            let r = crate::render::DocList {
                scope: label,
                items: docs.iter().map(|d| d.items).sum(),
                documents: docs,
                referring: Vec::new(),
                named: String::new(),
            };
            emit(f, &r, |s| if tree { r.tree_text(s) } else { r.text(s) })?;
        }
        Command::Info(InfoCli {
            paths,
            events,
            stamp,
        }) => {
            query_hint(ws, &paths, Asks::Nothing)?;
            let r = info::run(
                ws,
                &info::InfoArgs {
                    paths,
                    events,
                    stamp,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Coverage(a) => {
            query_hint(ws, &a.paths, Asks::Nothing)?;
            let mut r = coverage::run(
                ws,
                &coverage::CoverageArgs {
                    paths: a.paths,
                    rules: a.rule,
                    types: a.types,
                    summary: a.summary,
                    stamp: a.stamp,
                },
            )?;
            r.strict = a.strict;
            emit(f, &r, |s| r.text(s))?;
            if a.strict && !r.complete() {
                return Ok(ExitCode::from(1));
            }
        }
        Command::KnownGaps(a) => {
            let args = api::known_gaps::KnownGapsArgs {
                items: a.items,
                rules: a.rule,
                fields: a.field,
                add: a.add,
                reason: a.reason,
                check: a.check,
            };
            let r = api::known_gaps::run(ws, &args)?;
            emit(f, &r, |s| r.text(s))?;
            if a.strict && !r.none() {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Events(a) => {
            let args = api::events::EventsArgs {
                paths: a.paths,
                types: a.types,
                strict: a.strict,
                summary: a.summary,
                query: a.query,
                group_by: a.group_by,
                head: a.head,
            };
            let r = match api::events::run(ws, &args) {
                Ok(r) => r,
                Err(e) => {
                    // A path that is no file may be a query without `-q`; a glob is none.
                    if e.kind == tyr_core::ErrorKind::NotFound {
                        query_hint(ws, &args.paths, Asks::Query)?;
                    }
                    return Err(e.into());
                }
            };
            emit(f, &r, |s| r.text(s))?;
            if !r.ok {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Report(a) => {
            query_hint(ws, &a.paths, Asks::Nothing)?;
            let sections = (a.section.iter())
                .map(|s| api::report::Section::parse(s).map_err(|e| anyhow::anyhow!(e)))
                .collect::<Result<Vec<_>>>()?;
            let diff_marks = match a.diff_marks.as_str() {
                "markdown" => api::report::DiffMarks::Markdown,
                _ => api::report::DiffMarks::Html,
            };
            let r = api::report::report(
                ws,
                &api::report::ReportArgs {
                    paths: a.paths,
                    since: a.since,
                    base: a.base,
                    head: a.head,
                    strict: a.strict,
                    summary: a.summary,
                    limit: a.limit,
                    sections,
                    fields: a.field,
                    diff_marks,
                    diff_limit: a.diff_limit,
                    events: a.events,
                    group_by: a.group_by,
                },
            )?;
            let format = report_to.as_ref().map_or(f, |file| file.format);
            let text = match format {
                Format::Json => out_file::json(&r)?,
                Format::Text => r.file(Form::Markdown),
                Format::Html => r.file(Form::Html),
            };
            match report_to {
                None => out(&text)?,
                Some(file) => {
                    file.write(&text)?;
                    let verdict = tyr_core::written::verdict_line(&r).unwrap_or_default();
                    out(&format!("{}{verdict}", file.written()))?;
                }
            }
        }
        Command::List(a) => {
            query_hint(ws, &a.paths, Asks::Query)?;
            let args = list::ListArgs {
                query: a.query,
                types: a.types,
                field: a.field,
                linked_to: a.linked_to,
                full: a.full,
                paths: a.paths,
                obsolete: a.obsolete,
                project: a.project,
                select: a.select,
                count: a.count,
                group_by: a.group_by,
                limit: a.limit,
                offset: a.offset,
                search: a.search,
                sort: a.sort,
            };
            let r = list::list(ws, &args)?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Show(ShowCli {
            items,
            plain,
            rendered,
            use_layout,
            ..
        }) => {
            let mode = show_mode(plain, rendered)?;
            if let Some(item) = item_target(ws, &items)?.filter(|_| !use_layout) {
                let r = list::show(ws, &list::ShowArgs { item })?;
                emit(f, &r, |s| {
                    use crate::render::ShowText;
                    r.text_as(s, mode)
                })?;
                return Ok(ExitCode::SUCCESS);
            }
            // Every reference first: a page that silently lacks one item is worse than
            // an error.
            // A path stands for its items, in file order and then the order in the file
            // (the order of the scan), as if each were given in its place.
            let mut refs = Vec::new();
            for (k, arg) in items.iter().enumerate() {
                let which = |msg: &str| {
                    anyhow::anyhow!(
                        "{msg} (argument {} of {}); nothing shown",
                        k + 1,
                        items.len()
                    )
                };
                let named = if is_path(ws, arg) {
                    let found = items_in(ws, arg).map_err(|e| which(&e.message))?;
                    if found.is_empty() {
                        return Err(which(&format!("no items in '{arg}'")));
                    }
                    found
                } else {
                    vec![
                        ws.resolve_any(arg)
                            .map_err(|e| match missing_path(ws, arg) {
                                Some(m) => which(&m.to_string()),
                                None => which(&e.message),
                            })?,
                    ]
                };
                for r in named {
                    if !refs.contains(&r) {
                        refs.push(r);
                    }
                }
            }
            if use_layout {
                // A path stands for its items and the items its lists show.
                let mut laid: Vec<Laid> = Vec::new();
                for arg in &items {
                    let more: Vec<Laid> = if is_path(ws, arg) {
                        laid_in(ws, arg)?
                    } else {
                        vec![ws.resolve_any(arg)?.into()]
                    };
                    for l in more {
                        if !laid.contains(&l) {
                            laid.push(l);
                        }
                    }
                }
                show_by_layout(ws, &laid, f, mode, None)?;
                return Ok(ExitCode::SUCCESS);
            }
            let shown: Vec<list::ShowResult> =
                refs.iter().map(|&r| list::show_ref(ws, r)).collect();
            match f {
                Format::Html => return Err(only_reports_are_html()),
                Format::Json => out(&format!(
                    "{}\n",
                    serde_json::to_string_pretty(&serde_json::json!({ "items": shown }))?
                ))?,
                Format::Text => {
                    use crate::render::ShowText;
                    let s = Styles {
                        color: true,
                        tools: false,
                    };
                    let width = crate::render::terminal_width();
                    let mut text = String::new();
                    for (k, r) in shown.iter().enumerate() {
                        // A blank line between items, as in `log -p`.
                        if k > 0 {
                            text.push('\n');
                        }
                        text.push_str(&crate::difftext::item_rule(&r.summary, width, &s));
                        text.push('\n');
                        text.push_str(&r.text_as(&s, mode));
                    }
                    out(&text)?;
                }
            }
        }
        Command::Edit(EditCli { item }) => {
            // Not in an external this project's model marks `readonly: true`.
            if let Some(why) = ws.read_only_why() {
                Err(tyr_core::err!(ReadOnly, "{why}"))?;
            }
            // An external item can be opened too; it is changed in its own project.
            let r = ws.resolve_any(&item)?;
            let (path, line, col) = {
                let it = ws.snapshot().world().item(r);
                (it.path.clone(), it.line, it.col)
            };
            // The project the item is in, as it is before.
            let there = |ws: &Workspace| match ws.snapshot().world().member(r.project) {
                Some(m) if !r.is_local() => {
                    let home = m.project.model.id.clone().map(|id| api::Home {
                        dir: ws.project().model.root.clone(),
                        vcs: ws.project().model.vcs,
                        id,
                        read_only: None,
                    });
                    Workspace::open(&m.project.model.root, Access::ReadOnly)
                        .ok()
                        .map(|w| w.with_home(home))
                }
                _ => Some(ws.clone()),
            };
            let before = there(ws);
            editor::open(&path, line, col)?;
            // Report what the edit left behind in that file.
            ws.refresh()?;
            let mut now = there(ws);
            let still = (before.as_ref().zip(now.as_ref()))
                .and_then(|(before, now)| tyr_core::api::edited::still(before, now));
            // Checked in its own project, in which the path is.
            let r = check::run(
                now.as_mut().unwrap_or(ws),
                &check::CheckArgs {
                    paths: vec![path.to_string_lossy().into_owned()],
                    fix: false,
                    strict: false,
                    require_externals: false,
                    unscanned: false,
                    summary: false,
                    errors: false,
                    stamp: false,
                },
            )?;
            #[derive(Serialize)]
            struct Left<'a> {
                #[serde(flatten)]
                check: &'a check::CheckResult,
                #[serde(skip_serializing_if = "Option::is_none")]
                still: Option<api::still_decided::StillDecided>,
            }
            let left = Left { check: &r, still };
            emit(f, &left, |s| {
                let said = crate::render::still_text(s, left.still.as_ref(), false);
                format!("{said}{}", r.text(s))
            })?;
            return Ok(if r.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
        Command::Trace(a) => {
            let args = list::TraceArgs {
                item: a.item,
                up: a.up,
                down: a.down,
                depth: a.depth,
                link: a.link,
                obsolete: a.obsolete,
            };
            let r = list::trace(ws, &args)?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Set(SetCli {
            args,
            query,
            check,
            field,
            title,
            replace,
            with,
            text,
            from,
            expected,
        }) => {
            let (items, mut fields) = items_then_fields(args, query.is_some())?;
            fields.extend(field);
            let fields = long_values(ws, fields)?;
            let r = set::run(
                ws,
                &set::SetArgs {
                    items,
                    query,
                    fields,
                    check,
                    title,
                    replace,
                    with,
                    edits: match from.as_deref() {
                        None => Vec::new(),
                        Some(from) => read_json_list(from)?,
                    },
                    text: text_or_stdin(text, "the item text")?,
                    expected,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Delete(DeleteCli {
            item,
            expected,
            force,
            keep_text,
        }) => {
            let r = api::delete::run(
                ws,
                &api::delete::DeleteArgs {
                    shown: None,
                    items: item,
                    expected,
                    force,
                    keep_text,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Move(MoveCli {
            item,
            query,
            before,
            after,
            under,
            first,
            line,
            expected_line,
            to,
            expected,
        }) => {
            let r = api::moving::run(
                ws,
                &api::moving::MoveArgs {
                    items: item,
                    query,
                    before,
                    after,
                    under,
                    first,
                    line,
                    expected_line,
                    to,
                    expected,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Pins(PinsCli {}) => {
            let r = api::pins::pins(ws, &api::pins::PinsArgs {})?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Pin(PinCli { items, at }) => {
            let r = api::pins::pin(ws, &api::pins::PinArgs { items, at })?;
            emit(f, &r, |s| crate::render::pin_text(&r, s, false))?;
        }
        Command::Unpin(UnpinCli { items, all }) => {
            let r = api::pins::unpin(ws, &api::pins::UnpinArgs { items, all })?;
            emit(f, &r, |s| crate::render::pin_text(&r, s, true))?;
        }
        Command::Obsolete(ObsoleteCli {
            item,
            undo,
            expected,
        }) => {
            let r = obsolete::run(
                ws,
                &obsolete::ObsoleteArgs {
                    item,
                    undo,
                    expected,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Review(ReviewCli {
            targets,
            link,
            to,
            expected,
            group,
            undo,
            query,
            list,
            all,
            limit,
            no_reviewed_version,
            stamp,
            strict,
            // Only for the terminal UI, which ran above; a write refuses the last two
            // (`for_the_ui`).
            tui: _,
            readonly: _,
            no_mouse: _,
        }) => {
            for t in &targets {
                if !is_path(ws, t)
                    && ws.resolve_any(t).is_err()
                    && let Some(e) = missing_path(ws, t)
                {
                    return Err(e);
                }
            }
            if all && !targets.is_empty() && !list {
                return Err(tyr_core::err!(
                    InvalidInput,
                    "--all lists the reviewed links too, and marks none: add --list"
                )
                .into());
            }
            if strict && !targets.is_empty() && !list {
                return Err(tyr_core::err!(
                    InvalidInput,
                    "--strict judges a list of the links to review, not a review: add --list"
                )
                .into());
            }
            // Without ITEM|PATH nothing is written: the links are listed, with a hint.
            let bare = targets.is_empty() && !list && group.is_none();
            let args = review::ReviewArgs {
                items: targets,
                link_type: link,
                to,
                expected,
                expected_item: None,
                group,
                query,
                list: list || bare,
                all,
                limit,
                reviewed_version: !no_reviewed_version,
                stamp,
                undo,
                marks: Vec::new(),
                by_assistant: false,
            };
            let r = review::run(ws, &args)?;
            emit(f, &r, |s| r.text(s))?;
            if f == Format::Text && !r.reviewed && !r.undone {
                // What changed in each target since the version its links were reviewed
                // against, once for each target and version.
                let mut seen: Vec<(&tyr_core::api::ItemSummary, String)> = Vec::new();
                // A group shows its change itself.
                let alone = r.links.iter().any(|l| l.group.is_none());
                for l in r.links.iter().filter(|l| l.group.is_none() == alone) {
                    if let Some(c) = &l.reviewed_version {
                        let short = c.id[..c.id.len().min(8)].to_string();
                        let one = (&l.target, short);
                        if !seen.contains(&one) {
                            seen.push(one);
                        }
                    }
                }
                let tyr = review::tyr_here(ws);
                match seen.as_slice() {
                    [] => {}
                    [(target, short)] => eprintln!(
                        "{}",
                        tyr_core::hint!(
                            "hint: what changed in {} since {short}, the version reviewed: `{}`",
                            target.full_name(),
                            review::diff_command(ws, target, short)
                        )
                    ),
                    [(target, short), ..] => eprintln!(
                        "{}",
                        tyr_core::hint!(
                            "hint: what changed in a target since the version its row names: `{} diff TARGET --base VERSION`, such as `{}`",
                            tyr,
                            review::diff_command(ws, target, short)
                        )
                    ),
                }
            }
            // Not where every link waits for the right copy of its target's project.
            if bare && f == Format::Text && r.links.iter().any(|l| l.first.is_none()) {
                eprintln!(
                    "hint: after reading both items, `tyr review ITEM --to TARGET` confirms one link, `tyr review ITEM` all of ITEM's"
                );
            }
            if strict && !r.none_waiting() {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Impact(ImpactCli {
            base, head, paths, ..
        }) => {
            query_hint(ws, &paths, Asks::Changes)?;
            let r = history::impact(ws, &history::ImpactArgs { base, head, paths })?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Diff(a) => {
            let item = item_target(ws, &a.targets)?;
            let paths = if item.is_some() {
                Vec::new()
            } else {
                query_hint(ws, &a.targets, Asks::Query)?;
                a.targets
            };
            let mut only = diff_parts(&a.opts.only)?;
            let mut query = a.query;
            if a.markdown {
                if f == Format::Json {
                    bail!("--markdown writes text; leave out --markdown or `--format json`");
                }
                if item.is_some() {
                    bail!("release notes tell of many items: give paths or a query, not an item");
                }
                if only.contains(&diff::Part::Links) {
                    bail!("release notes show no links: leave them out of --only");
                }
                // What it leaves out is counted by the query's answer: of all items without one.
                query =
                    (query.filter(|q| !q.trim().is_empty())).or_else(|| Some("true".to_string()));
                if only.is_empty() {
                    only.push(diff::Part::Text);
                }
            }
            let args = diff::DiffArgs {
                item,
                paths,
                base: a.base,
                head: a.head,
                commit: a.commit,
                query,
                only,
                fields: a.opts.fields.clone(),
                context: a.opts.context,
                ignore_whitespace: a.opts.ignore_whitespace,
                summary: a.summary,
                test_code: Default::default(),
                outside: None,
            };
            let r = match diff::diff(ws, &args) {
                Err(e) if e.kind == tyr_core::ErrorKind::NotFound => {
                    query_hint(ws, args.item.as_slice(), Asks::Query)?;
                    return Err(e.into());
                }
                r => r?,
            };
            if a.markdown {
                // Lossy: a path that is no Unicode is one here too.
                let since = match &args.commit {
                    Some(c) => format!("the version before {c}"),
                    None => args.base.clone().unwrap_or_else(|| r.base.label.clone()),
                };
                let to = (args.commit.clone().or(args.head.clone()))
                    .unwrap_or_else(|| r.head.label.clone());
                let notes = crate::render::release_notes(&r, &as_given(), (&since, &to));
                out(&notes)?;
                return Ok(ExitCode::SUCCESS);
            }
            let width = crate::render::terminal_width();
            emit(f, &r, |s| diff_text(&a.opts, width, s).render(&r))?;
            // A query says what is shown, never what differs.
            let differs = || -> Result<bool> {
                if r.differs() || args.query.is_none() {
                    return Ok(r.differs());
                }
                let whole = diff::DiffArgs {
                    query: None,
                    ..args.clone()
                };
                Ok(diff::diff(ws, &whole)?.differs())
            };
            if a.exit_code && differs()? {
                return Ok(ExitCode::from(1));
            }
        }
        Command::Log(LogCli {
            targets,
            limit,
            depth,
            since,
            next,
            patch,
            opts,
            tui: _,
        }) => {
            let item = item_target(ws, &targets)?;
            // The history may tell of an item that is gone. Else the name may be a path's, or
            // a query.
            let named = item.clone();
            let or_a_path = |mut e: tyr_core::Error| -> anyhow::Error {
                if e.message.starts_with("no item matches '") {
                    if let Err(hint) = query_hint(ws, named.as_slice(), Asks::Changes) {
                        return hint;
                    }
                    e.message = (e.message).replacen(
                        "no item matches '",
                        "no item, file or directory '",
                        1,
                    );
                }
                e.into()
            };
            let paths = if item.is_some() {
                Vec::new()
            } else {
                query_hint(ws, &targets, Asks::Changes)?;
                targets
            };
            // The diff options imply the diffs.
            let patch = patch || opts.any();
            let args = history::LogArgs {
                item,
                paths,
                limit: Some(limit),
                depth,
                since,
                next,
                patch,
                only: diff_parts(&opts.only)?,
                fields: opts.fields.clone(),
                context: opts.context,
                ignore_whitespace: opts.ignore_whitespace,
                own: false,
            };
            if !matches!(f, Format::Text) {
                let r = history::log(ws, &args).map_err(or_a_path)?;
                emit(f, &r, |s| r.text(s))?;
                return Ok(ExitCode::SUCCESS);
            }
            // Print each commit as it is found.
            let s = Styles {
                color: true,
                tools: false,
            };
            let width = crate::render::terminal_width();
            let text = diff_text(&opts, width, &s);
            let (for_item, since) = (args.item.is_some(), args.since.is_some());
            let mut any = false;
            let mut end = history::LogEnd::default();
            history::log_each(ws, &args, |e| {
                let piece = match e {
                    history::LogEvent::Start(start) => {
                        any = !start.working_tree.is_empty()
                            || !start.working_tree_diffs.is_empty()
                            || !start.working_tree_model.is_empty()
                            || start.uncommitted == Some(true);
                        if patch {
                            text.log_start(&start, width)
                        } else {
                            crate::render::log_start_text(&start, &s)
                        }
                    }
                    history::LogEvent::Commit(c) => {
                        any = true;
                        if patch {
                            text.log_commit(&c, width)
                        } else {
                            crate::render::commit_log_text(&c, for_item, &s)
                        }
                    }
                    history::LogEvent::Note(n) => format!("{}\n", s.warn(&n)),
                    history::LogEvent::End(e) => {
                        end = e;
                        return Ok(true);
                    }
                };
                out_more(&piece)
            })
            .map_err(or_a_path)?;
            if !any {
                out(&crate::render::log_empty_text(for_item, since, &end, &s))?;
            }
            out(&crate::render::log_end_text(&end, &s))?;
        }
        Command::Create(a) => {
            // `tyr create FILE --like ITEM`: a single word that is a file and no type.
            let model = &ws.project().model;
            let is_file = |t: &String| {
                model.item_type(t).is_none() && model.file_type_for(Path::new(t)).is_some()
            };
            let (item_type, file) = match (a.item_type, a.file) {
                (Some(t), None) if is_file(&t) => (None, Some(PathBuf::from(t))),
                given => given,
            };
            let args = create::CreateArgs {
                item_type: item_type.unwrap_or_default(),
                like: a.like,
                file,
                title: a.title,
                fields: long_values(ws, a.field)?,
                after: a.after,
                before: a.before,
                under: a.under,
                first: a.first,
                line: a.line,
                link: a.link,
                heading: a.heading,
                doc_title: a.doc_title,
                intro: a.intro,
                items: match a.from.as_deref() {
                    None => Vec::new(),
                    Some(from) => read_json_list(from)?,
                },
                text: text_or_stdin(a.text, "the item text")?,
                prose: text_or_stdin(a.prose, "the document's text")?,
                expected: a.expected,
                expected_like: None,
                unreviewed: false,
                links_read: Vec::new(),
                like_links: None,
                check: a.check,
            };
            let r = match create::run_any(ws, &args)? {
                create::CreateOutput::One(r) => r,
                many => {
                    emit(f, &many, |s| many.text(s))?;
                    return Ok(ExitCode::SUCCESS);
                }
            };
            emit(f, &r, |s| r.text(s))?;
            if a.edit {
                match (&r.file, r.line) {
                    (Some(file), Some(line)) => {
                        // Written: other writers may go on while you edit. Nothing is
                        // written after the editor closes.
                        *lock = None;
                        let root = &ws.project().model.root;
                        editor::open(&root.join(file), line, 1)?;
                    }
                    _ => {
                        bail!("--edit needs a FILE, --after or --before: the item was only printed")
                    }
                }
            }
        }
        Command::Link(LinkCli {
            args,
            query,
            instead_of,
            unreviewed,
            expected,
        }) => {
            let (from, link_type, to) = match instead_of {
                Some(_) => link::from_positional_instead(ws, &args, query.is_some())?,
                None => link::from_positional(ws, &args, query.is_some())?,
            };
            let args = link::LinkArgs {
                from,
                query,
                link_type,
                to,
                instead_of,
                unreviewed,
                expected,
                count_without: false,
                expected_to: None,
                to_read: None,
            };
            let r = link::run_link(ws, &args)?;
            emit(f, &r, |s| r.text(s, false))?;
        }
        Command::Ref(RefCli {
            from,
            to,
            show,
            mention,
            list,
            query,
            sort,
            limit,
            query_project,
            table,
            columns,
            expected,
            before,
            after,
            remove,
            line,
            all,
            check,
        }) => {
            let r = tyr_core::api::reference::run(
                ws,
                &tyr_core::api::reference::RefArgs {
                    from,
                    to,
                    show,
                    mention,
                    list,
                    query,
                    sort,
                    limit,
                    query_project,
                    table,
                    columns,
                    expected,
                    before,
                    after,
                    remove,
                    line,
                    all,
                    check,
                },
            )?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Unlink(UnlinkCli {
            args,
            query,
            expected,
        }) => {
            let (from, link_type, to) = link::from_positional(ws, &args, query.is_some())?;
            let args = link::UnlinkArgs {
                from,
                query,
                link_type,
                to,
                expected,
                count_without: false,
            };
            let r = link::run_unlink(ws, &args)?;
            emit(f, &r, |s| r.text(s, true))?;
        }
        Command::Init(InitCli { .. })
        | Command::Completions(CompletionsCli { .. })
        | Command::Config(ConfigCli { .. })
        | Command::Mcp(McpCli { .. })
        | Command::Webui(_)
        | Command::Point(_)
        | Command::Guide
        | Command::SelfTest(_)
        | Command::Model(ModelCli { .. })
        | Command::Schema(SchemaCli { .. })
        | Command::Tui(TuiCli { .. }) => {
            unreachable!("handled before loading the project")
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// `tyr config`: where the user's configuration is, and the editor it gives.
fn config_command(init: bool, f: Format) -> Result<ExitCode> {
    let path = config::path();
    if init {
        let Some(p) = &path else {
            bail!("cannot tell where tyr-config.yml goes: set HOME (or APPDATA), or TYR_CONFIG");
        };
        if p.exists() {
            bail!("{} already exists", p.display());
        }
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).with_context(|| format!("cannot create {}", d.display()))?;
        }
        std::fs::write(p, config::TEMPLATE)
            .with_context(|| format!("cannot write {}", p.display()))?;
        out(&format!("created {}\n", p.display()))?;
        return Ok(ExitCode::SUCCESS);
    }
    let (cfg, _) = config::load()?;
    let ed = editor::Editor::current()?;
    let exists = path.as_ref().is_some_and(|p| p.exists());
    let v = serde_json::json!({
        "path": path.as_ref().map(|p| p.to_string_lossy()),
        "exists": exists,
        "editor": {"command": ed.words, "source": ed.source},
        "tui": {"mouse": cfg.tui.mouse()},
        "watch": {"walk_every": cfg.watch.walk_every().as_secs()},
    });
    emit(f, &v, |s| {
        let place = match &path {
            Some(p) if exists => p.display().to_string(),
            Some(p) => format!(
                "{} {}",
                p.display(),
                s.dim("(not found: defaults apply; tyr config --init writes one)")
            ),
            None => s.dim("(no location: HOME and APPDATA are not set)"),
        };
        format!(
            "{} {place}\n{} {}  {}\n{} {}\n{} every {} s\n",
            s.bold("Config"),
            s.bold("Editor"),
            ed.words.join(" "),
            s.dim(&format!("(from {})", ed.source)),
            s.bold("TUI mouse"),
            if cfg.tui.mouse() { "on" } else { "off" },
            s.bold("Walk"),
            cfg.watch.walk_every().as_secs()
        )
    })?;
    Ok(ExitCode::SUCCESS)
}

/// The commands whose arguments [`query_hint`] looks at, by what they do with a query.
#[derive(Clone, Copy)]
enum Asks {
    /// They take one, with `-q`.
    Query,
    /// They tell of changes and take none: `tyr diff` does.
    Changes,
    /// They take none.
    Nothing,
}

/// Positional arguments are paths. One that does not exist but reads like a query was
/// probably meant as one (before 0.2, `tyr list QUERY` took it positionally): say how to
/// give it, or which command takes it.
fn query_hint(ws: &Workspace, paths: &[String], asks: Asks) -> Result<()> {
    for p in paths {
        let looks_like_query = ["==", "!=", "&&", "||", "(", "\"", ">=", "<="]
            .iter()
            .any(|t| p.contains(t));
        if looks_like_query && !ws.locate(p).exists() {
            let query = shell::option("-q", &shell::query(p), |p| shell::single_quoted(p, ""));
            let hint = match asks {
                Asks::Query => match query.text() {
                    Some(query) => format!("To filter with a query, use {query}"),
                    None => format!("To filter with a query, use -q. {}", shell::NO_COMMAND),
                },
                Asks::Changes => tyr_core::hint!(
                    "This command takes no query; `tyr diff {}` shows what changed in \
                     the items it finds",
                    query
                ),
                Asks::Nothing => tyr_core::hint!(
                    "This command takes no query; `tyr list {}` lists the items it finds",
                    query
                ),
            };
            bail!("no file or directory '{p}'. {hint}");
        }
    }
    Ok(())
}

fn init(
    dir: &Path,
    f: Format,
    force: bool,
    id: Option<String>,
    index: Option<String>,
) -> Result<ExitCode> {
    // Only here: over MCP `force` stays an argument that nothing suggests. The command as
    // given, `-C DIR` and all: elsewhere it would start another model over.
    let args = api::init::InitArgs { force, id, index };
    let r = api::init::run_locking(dir, &args, &write_lock).map_err(|mut e| {
        if e.message.contains(api::init::NOT_WRITTEN) {
            e.message +=
                &tyr_core::hint!("\nhint: `{} --force` starts over, losing it", as_given());
        }
        e
    })?;
    emit(f, &r, |_| r.text(&Styles::PLAIN))?;
    Ok(ExitCode::SUCCESS)
}

fn completions(shell: &str) -> Result<ExitCode> {
    let shells = Shells::builtins();
    let sh = shells.completer(shell).context("unsupported shell")?;
    // The script calls tyr back; use the path tyr was started with when it has one, so a
    // binary that is not on PATH still completes.
    let argv0 = std::env::args_os()
        .next()
        .map(PathBuf::from)
        .unwrap_or_else(|| "tyr".into());
    let completer = if argv0.components().count() > 1 {
        let abs = std::path::absolute(&argv0).unwrap_or(argv0);
        tyr_core::edit::normalize(&abs)
            .to_string_lossy()
            .into_owned()
    } else {
        "tyr".to_string()
    };
    let mut buf = Vec::new();
    sh.write_registration("COMPLETE", "tyr", "tyr", &completer, &mut buf)?;
    out(&String::from_utf8_lossy(&buf))?;
    Ok(ExitCode::SUCCESS)
}

#[cfg(test)]
mod tests {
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
                let batch =
                    props[arg]["items"]["$ref"].is_string() && ids.iter().any(|i| i == "from");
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
        let log =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../CHANGELOG.md"))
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
                let alone = !synopsis[..i]
                    .ends_with(|c: char| c.is_ascii_alphanumeric() || c == '-')
                    && x.is_ascii_alphabetic()
                    && !next.is_some_and(|c| c.is_ascii_alphanumeric() || c == '-');
                let known =
                    global_shorts.contains(&x) || args.iter().any(|a| a.get_short() == Some(x));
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
}
