use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{Context, Result, bail};
use clap::{CommandFactory, Parser};
use clap_complete::env::{CompleteEnv, Shells};
use serde::Serialize;

mod cli;
mod complete;
#[cfg(feature = "mcp")]
mod mcp;
mod render;
#[cfg(feature = "tui")]
mod tui;

use crate::cli::{Cli, ColorArg, Command, Format};
use crate::render::{LinkText, Styles, Text};
use tyr_core::commands::{self, Session};
use tyr_core::model::{MODEL_NAMES, Model, STARTER_MODEL};

fn main() -> ExitCode {
    // When the shell asks for completions, answer and exit before normal parsing.
    CompleteEnv::with_factory(Cli::command).complete();

    let cli = Cli::parse();
    anstream::ColorChoice::write_global(match cli.color {
        ColorArg::Auto => anstream::ColorChoice::Auto,
        ColorArg::Always => anstream::ColorChoice::Always,
        ColorArg::Never => anstream::ColorChoice::Never,
    });
    match run(cli) {
        Ok(code) => code,
        Err(e) => {
            let s = Styles { color: true };
            let _ = writeln!(anstream::stderr(), "{} {e:#}", s.err("error:"));
            ExitCode::from(2)
        }
    }
}

fn out(text: &str) -> Result<()> {
    let mut o = anstream::stdout();
    match o.write_all(text.as_bytes()).and_then(|_| o.flush()) {
        // A closed pipe (e.g. `tyr list | head`) is not an error.
        Err(e) if e.kind() == std::io::ErrorKind::BrokenPipe => Ok(()),
        r => r.context("cannot write output"),
    }
}

fn emit<T: Serialize>(
    format: Format,
    value: &T,
    text: impl FnOnce(&Styles) -> String,
) -> Result<()> {
    match format {
        Format::Json => out(&format!("{}\n", serde_json::to_string_pretty(value)?)),
        Format::Text => out(&text(&Styles { color: true })),
    }
}

fn run(cli: Cli) -> Result<ExitCode> {
    let cwd = std::env::current_dir().context("cannot determine the current directory")?;
    let dir = match &cli.dir {
        Some(d) => cwd.join(d),
        None => cwd,
    };
    let f = cli.format;
    match cli.command {
        Command::Init { force } => init(&dir, force),
        Command::Completions { shell } => completions(shell.name()),
        #[cfg(feature = "mcp")]
        Command::Mcp { readonly } => {
            crate::mcp::run(&dir, readonly)?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(not(feature = "mcp"))]
        Command::Mcp { .. } => bail!("this tyr was built without the MCP server (feature 'mcp')"),
        #[cfg(feature = "tui")]
        Command::Tui { id } => {
            crate::tui::run(Session::load(&dir)?, id.as_deref())?;
            Ok(ExitCode::SUCCESS)
        }
        #[cfg(not(feature = "tui"))]
        Command::Tui { .. } => bail!("this tyr was built without the terminal UI (feature 'tui')"),
        Command::Model => {
            let m = Model::discover(&dir)?;
            emit(f, &m.to_json(), |_| m.describe())?;
            Ok(ExitCode::SUCCESS)
        }
        cmd => {
            let mut session = Session::load(&dir)?;
            run_project(&mut session, cmd, f)
        }
    }
}

fn run_project(session: &mut Session, cmd: Command, f: Format) -> Result<ExitCode> {
    use commands::*;
    match cmd {
        Command::Check { fix } => {
            let r = check::run(session, &check::CheckArgs { fix })?;
            emit(f, &r, |s| r.text(s))?;
            return Ok(if r.ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            });
        }
        Command::Stats => {
            let r = stats::run(session, &stats::StatsArgs {})?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::List(a) => {
            let args = list::ListArgs {
                query: a.query,
                types: a.types,
                field: a.field,
                linked_to: a.linked_to,
            };
            let r = list::list(session, &args)?;
            emit(f, &r.items, |s| r.text(s))?;
        }
        Command::Show { item } => {
            let r = list::show(session, &list::ShowArgs { item })?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Trace(a) => {
            let args = list::TraceArgs {
                item: a.item,
                up: a.up,
                down: a.down,
                depth: a.depth,
                link: a.link,
            };
            let r = list::trace(session, &args)?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Create(a) => {
            let args = create::CreateArgs {
                item_type: a.item_type,
                file: a.file,
                title: a.title,
                field: a.field,
                after: a.after,
                link: a.link,
            };
            let r = create::run(session, &args)?;
            emit(f, &r, |s| r.text(s))?;
        }
        Command::Link { args } => {
            let r = link::link(session, &link::LinkArgs::from_positional(&args)?)?;
            emit(f, &r, |s| r.text(s, false))?;
        }
        Command::Unlink { args } => {
            let r = link::unlink(session, &link::LinkArgs::from_positional(&args)?)?;
            emit(f, &r, |s| r.text(s, true))?;
        }
        Command::Init { .. }
        | Command::Completions { .. }
        | Command::Mcp { .. }
        | Command::Model
        | Command::Tui { .. } => {
            unreachable!("handled before loading the project")
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn init(dir: &Path, force: bool) -> Result<ExitCode> {
    let existing: Vec<PathBuf> = MODEL_NAMES
        .iter()
        .map(|n| dir.join(n))
        .filter(|p| p.exists())
        .collect();
    if !existing.is_empty() && !force {
        bail!(
            "{} already exists (use --force to overwrite)",
            existing[0].display()
        );
    }
    let parent = dir.parent().and_then(|p| Model::find(p).ok());
    let path = existing
        .into_iter()
        .next()
        .unwrap_or_else(|| dir.join(MODEL_NAMES[0]));
    std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    std::fs::write(&path, STARTER_MODEL)
        .with_context(|| format!("cannot write {}", path.display()))?;
    let mut msg = format!("created {}\n", path.display());
    if let Some(p) = parent {
        msg.push_str(&format!(
            "note: this directory was part of the project at {}; it is now a separate project\n",
            p.display()
        ));
    }
    msg.push_str("next: edit the model, then `tyr create <TYPE> <FILE>` and `tyr check`\n");
    out(&msg)?;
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
