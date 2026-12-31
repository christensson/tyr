//! `tyr tui`: browse items and walk their links.

pub mod activity;
pub mod app;
pub mod builder;
pub mod check;
pub mod diff;
pub mod document;
pub mod find;
pub mod impact;
pub mod log;
pub mod markdown;
pub mod mddiff;
pub mod model;
pub mod pins;
pub mod project;
pub mod results;
pub mod review;
pub mod search;
pub mod tree;
pub mod ui;
pub mod view;
pub mod worddiff;

use anyhow::Result;
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{Action, App};
use tyr_core::api::Workspace;
use tyr_core::api::events::results::ResultsArgs;

/// What reaches the terminal UI from the MCP server it runs (`tyr tui --mcp`).
#[derive(Debug, Clone)]
#[cfg_attr(not(feature = "mcp-http"), allow(dead_code))]
pub enum Incoming {
    /// The project changed (an agent wrote, or a file changed on disk): read it again now.
    /// What the server said of it, when it said (not after a reconnection or a lag).
    Changed(Option<activity::Change>),
    /// The history changed (a commit, checkout or pull): read the Log, Impact and Review
    /// again now.
    History,
    /// An agent points the user at places (`tyr point`), or such a request changed:
    /// answered, a place seen, or marked by a change.
    Point(tyr_core::api::point::PointRequest),
}

/// The terminal UI's line to the MCP server it runs.
pub struct Link {
    pub rx: std::sync::mpsc::Receiver<Incoming>,
    /// The answers to requests (`tyr point`): `{request, seen?, answer?}`, as the web UI
    /// sends them.
    pub answers: std::sync::mpsc::Sender<serde_json::Value>,
    /// Where the MCP endpoint is and its token, for `P`.
    pub about: String,
    /// Tells the server to stop: it takes no new connection.
    pub stop: Box<dyn FnOnce() + Send>,
    /// Told once no write of an agent is under way any more, and its answer is sent.
    pub ended: std::sync::mpsc::Receiver<()>,
}

impl Link {
    /// Stop the server, and wait for the writes agents asked for: at most 30 s, saying on
    /// standard error after one that it waits. The terminal is the user's again by then.
    fn end(self) {
        use std::sync::mpsc::RecvTimeoutError::Timeout;
        use std::time::Duration;
        (self.stop)();
        if let Err(Timeout) = self.ended.recv_timeout(Duration::from_secs(1)) {
            eprintln!("waiting for an agent's write to finish");
            let _ = self.ended.recv_timeout(Duration::from_secs(29));
        }
    }
}

/// The view the TUI opens in.
pub enum Start {
    /// The focused item between its neighbours, with the files of a run for Results in Check.
    Browse { events: Vec<String> },
    /// The Log perspective (`tyr diff --tui`, `tyr log --tui`): the log of the diff's
    /// item, or of all items in the scope, the diff beside it.
    Log {
        diff: Box<diff::DiffView>,
        /// Compare the diff's versions and select them in the log; else what the newest
        /// row changed.
        match_rows: bool,
        /// With no uncommitted change, show the last commit and say so.
        explain: bool,
    },
    /// The focused item's document (`tyr doc --tui`), or `file` when given (one that lists
    /// the focused item).
    Document { file: Option<String> },
    /// The tree (`tyr list --tui`, `tyr trace --tui`): obsolete items shown or not, and the
    /// focused item's upstream or downstream list selected.
    Tree {
        obsolete: bool,
        side: Option<app::Side>,
    },
    /// The Check perspective (`tyr check --tui`, `tyr coverage --tui`).
    Check(check::Options),
    /// The view Results of Check (`tyr events --tui`).
    Results(ResultsArgs),
    /// The Review perspective (`tyr review --tui`).
    Review,
    /// The Impact perspective (`tyr impact --tui`), compared with `base` (default: the last
    /// commit).
    Impact { base: Option<String> },
    /// The Model perspective (`tyr model --tui`).
    Model,
}

/// Show the first view. Returns the perspective that reads what it shows before the first
/// draw, and whose failure to open is an error ([`App::start_error`]).
fn begin(app: &mut App, view: Start) -> Option<app::Perspective> {
    use app::Perspective as P;
    match view {
        Start::Browse { events } => {
            app.name_results(ResultsArgs {
                paths: events,
                head: None,
            });
            None
        }
        Start::Log {
            diff,
            match_rows,
            explain,
        } => {
            // The focused item, to switch to with m from the log of all items.
            let item = diff.item.clone().or_else(|| {
                app.focus
                    .filter(|f| f.is_local())
                    .map(|f| app.ws.item_ref(f).id.clone())
            });
            let subject = match &diff.item {
                Some(id) => log::Subject::Item(id.clone()),
                None => log::Subject::Project,
            };
            // Not the hint for browsing: the Log has its own keys in the footer.
            app.status.clear();
            app.open_history(subject, item, *diff, match_rows, explain);
            Some(P::Log)
        }
        Start::Document { file } => {
            app.set_perspective(app::Perspective::Document);
            if let Some(f) = file {
                app.show_document(0, &f);
            }
            None
        }
        Start::Tree { obsolete, side } => {
            if obsolete && !app.tree.show_obsolete {
                app.toggle_obsolete();
            }
            if let Some(side) = side {
                app.active = side;
                app.pane = app::Pane::Lists;
            }
            None
        }
        Start::Check(options) => {
            app.open_check(options);
            Some(P::Check)
        }
        Start::Results(args) => {
            app.name_results(args);
            app.open_results();
            Some(P::Check)
        }
        Start::Review => {
            app.status.clear();
            app.set_perspective(P::Review);
            Some(P::Review)
        }
        Start::Impact { base } => {
            app.open_impact(base);
            Some(P::Impact)
        }
        Start::Model => {
            app.set_perspective(P::Model);
            None
        }
    }
}

pub fn run(
    ws: Workspace,
    start: Option<&str>,
    query: Option<&str>,
    paths: &[String],
    view: Start,
    mouse: bool,
) -> Result<()> {
    show(prepare(ws, start, query, paths, view, mouse)?, None)
}

/// Make the TUI ready to [`show`]: every error of the arguments and of what the first
/// view reads, then a terminal missing, is an ordinary error message, said before anything
/// takes over the terminal or serves (`tyr tui --mcp`).
pub fn prepare(
    ws: Workspace,
    start: Option<&str>,
    query: Option<&str>,
    paths: &[String],
    view: Start,
    mouse: bool,
) -> Result<App> {
    // It goes on while the history changes.
    tyr_core::vcs::keep_nothing();
    let mut app = App::new(ws, start)?;
    app.mouse = mouse;
    app.walk_every = crate::config::walk_every();
    app.set_scope(paths)?;
    if let Some(q) = query {
        app.apply_filter(q).map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    // Read what the first view shows before taking over the terminal, so that a failure
    // (no version control, an unknown revision) is an ordinary error message.
    if let Some(p) = begin(&mut app, view) {
        app.load();
        if let Some(e) = app.start_error(p) {
            anyhow::bail!("{e}");
        }
    }
    if let Some(e) = app.results_refused() {
        anyhow::bail!("{e}");
    }
    need_terminal()?;
    Ok(app)
}

/// Run the TUI [`prepare`]d, beside the MCP server of `link` when given, until it quits.
pub fn show(mut app: App, link: Option<Link>) -> Result<()> {
    app.mcp = link.as_ref().map(|l| l.about.clone());
    app.on_screen = true;
    app.look_at_cut_off();
    app.look_at_merge();
    let root = app.ws.project().model.root.clone();
    // Before the terminal is the UI's: from here SIGTERM gives it back.
    let stop = stop_on_sigterm();
    let mut terminal = ratatui::init();
    std::thread::spawn(move || stop_without_terminal(&root));
    // ratatui restores the terminal on a panic; the mouse is given back first. A thread that
    // panics beside this one ends alone: the UI goes on, and writing to its screen would
    // break it.
    let restore = std::panic::take_hook();
    let ui = std::thread::current().id();
    std::panic::set_hook(Box::new(move |info| {
        if std::thread::current().id() == ui {
            set_mouse(false);
            restore(info);
        }
    }));
    set_mouse(app.mouse);
    let result = event_loop(&mut terminal, &mut app, link.as_ref(), &stop);
    set_mouse(false);
    ratatui::restore();
    if let Some(link) = link {
        link.end();
    }
    result
}

/// A flag that SIGTERM (`kill PID`) sets instead of ending tyr at once, which would leave the
/// terminal in the UI's screen with the mouse on: the event loop then quits as `q` does. A second
/// SIGTERM ends tyr at once. Never set on Windows, which has no such signal.
fn stop_on_sigterm() -> std::sync::Arc<std::sync::atomic::AtomicBool> {
    let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    #[cfg(unix)]
    {
        use signal_hook::{consts::SIGTERM, flag};
        // In this order: the first signal finds the flag unset. Where they cannot be set,
        // SIGTERM ends tyr as it does any program.
        let _ = flag::register_conditional_shutdown(SIGTERM, 128 + SIGTERM, stop.clone())
            .and_then(|_| flag::register(SIGTERM, stop.clone()));
    }
    stop
}

/// Wait at most `idle` for an event with `poll`: whether one came. Looks at `stop` every half
/// second.
fn event_within(
    idle: std::time::Duration,
    stop: &std::sync::atomic::AtomicBool,
    mut poll: impl FnMut(std::time::Duration) -> std::io::Result<bool>,
) -> std::io::Result<bool> {
    let until = std::time::Instant::now() + idle;
    loop {
        let left = until.saturating_duration_since(std::time::Instant::now());
        if poll(left.min(std::time::Duration::from_millis(500)))? {
            return Ok(true);
        }
        if left.is_zero() || stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(false);
        }
    }
}

/// The terminal UI reads keys from standard input and draws on standard output: refuse to
/// start when either is not a terminal (a script, an agent, a pipe), with what to use
/// instead.
pub fn need_terminal() -> tyr_core::Result<()> {
    use std::io::IsTerminal;
    let not = match (
        std::io::stdin().is_terminal(),
        std::io::stdout().is_terminal(),
    ) {
        (true, true) => return Ok(()),
        (false, true) => "standard input is not one",
        (true, false) => "standard output is not one",
        (false, false) => "standard input and output are not one",
    };
    Err(tyr_core::err!(
        NotAllowed,
        "the terminal UI needs a terminal: {not} (a script, an agent or a pipe runs it). \
         An agent reads with `tyr show ITEM` and shows the user places with `tyr point`"
    ))
}

/// Stop the process once its terminal is gone (the window closed, the tmux session killed,
/// the connection lost) while SIGHUP, which would have ended it, is ignored (`nohup`, some
/// tools that start programs). Input then reads as ended at once, and crossterm reads it
/// again and again without returning, spinning a core: so a thread of its own looks every
/// second. A write under way, of this UI or of its MCP server, ends first.
fn stop_without_terminal(root: &std::path::Path) {
    while !terminal_gone() {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
    // Nothing is written here. Without a usable runtime directory the lock cannot be
    // taken, and a writer that does not end within 30 s (whatever `TYR_LOCK_WAIT` says)
    // is not waited for: stop all the same.
    let _lock = tyr_core::lock::WriteLock::wait(root, tyr_core::lock::WAIT, &|_| {}).ok();
    // Restore what can be; mostly the terminal is gone, and writing to it fails.
    let _ = ratatui::try_restore();
    let _ = std::io::Write::write_all(
        &mut std::io::stderr(),
        b"error: the terminal UI stopped: its terminal went away\n",
    );
    std::process::exit(2);
}

/// Whether the terminal went away: standard input or output is no longer one, or (on Unix)
/// standard input is hung up, which a pseudo-terminal whose other end closed may say
/// before it stops being a terminal (macOS). Polled for nothing to read, so no key is taken.
fn terminal_gone() -> bool {
    if need_terminal().is_err() {
        return true;
    }
    #[cfg(unix)]
    {
        use rustix::event::{PollFd, PollFlags, Timespec, poll};
        let stdin = std::io::stdin();
        let mut fds = [PollFd::new(&stdin, PollFlags::empty())];
        let now = Timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        if poll(&mut fds, Some(&now)).is_ok_and(|n| n > 0) {
            return fds[0].revents().intersects(PollFlags::HUP | PollFlags::ERR);
        }
    }
    false
}

/// Write `text` in the status line at once, while the UI thread waits (for the write
/// lock) and cannot draw; the caller sets [`App::repaint`], so that the next draw
/// repaints the whole screen.
pub(crate) fn say_now(text: &str) {
    use ratatui::crossterm::style::{Color, Print, SetForegroundColor};
    use ratatui::crossterm::{cursor::MoveTo, queue, style::ResetColor, terminal};
    let Ok((width, height)) = terminal::size() else {
        return;
    };
    let text: String = format!(" {text}").chars().take(width.into()).collect();
    let mut out = std::io::stdout();
    let _ = queue!(
        out,
        MoveTo(0, height.saturating_sub(1)),
        terminal::Clear(terminal::ClearType::CurrentLine),
        SetForegroundColor(Color::Yellow),
        Print(text),
        ResetColor
    );
    let _ = std::io::Write::flush(&mut out);
}

/// Turn the terminal's mouse capture on or off. While it is on, clicks and the wheel come
/// to the TUI, and the terminal selects text only with Shift (Option on macOS) held.
fn set_mouse(on: bool) {
    use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
    let mut out = std::io::stdout();
    let _ = if on {
        ratatui::crossterm::execute!(out, EnableMouseCapture)
    } else {
        ratatui::crossterm::execute!(out, DisableMouseCapture)
    };
}

/// Take what the MCP server sent, and send it the answers given since. `due`: files
/// changed (or the history) that are not read again yet; a dialog open waits for browsing
/// again, and then the times on disk tell which of the two it was.
fn exchange(app: &mut App, link: Option<&Link>, due: &mut bool) {
    let Some(link) = link else { return };
    while let Ok(m) = link.rx.try_recv() {
        match m {
            Incoming::Changed(c) => {
                if let Some(c) = c {
                    app.activity.expect(&c);
                }
                *due = true
            }
            Incoming::History if !app.may_rescan() => *due = true,
            other => app.incoming(other),
        }
    }
    if *due && app.may_rescan() {
        *due = false;
        // The server walks; a file that gained its first tag is found by a walk here too.
        app.files_changed_by(true);
    }
    for a in app.answers.drain(..) {
        let _ = link.answers.send(a);
    }
}

/// How often the files are looked at.
pub(crate) const LOOK: std::time::Duration = std::time::Duration::from_secs(2);

fn event_loop(
    terminal: &mut ratatui::DefaultTerminal,
    app: &mut App,
    link: Option<&Link>,
    stop: &std::sync::atomic::AtomicBool,
) -> Result<()> {
    app.fit(terminal.size()?.width);
    // With an MCP server, what it sends is taken often; else the files are looked at now
    // and then.
    let idle = match link {
        Some(_) => std::time::Duration::from_millis(250),
        None => LOOK,
    };
    let mut looked = std::time::Instant::now();
    let mut woke = looked;
    let mut due = false;
    loop {
        if stop.load(std::sync::atomic::Ordering::Relaxed) {
            return Ok(());
        }
        exchange(app, link, &mut due);
        app.follow_results();
        if std::mem::take(&mut app.repaint) {
            terminal.clear()?;
        }
        terminal.draw(|f| ui::draw(f, app))?;
        if app.pending() {
            // Read what the view waits for once the keys stop: holding ↓ in the log does
            // not compare every commit passed.
            if !event::poll(std::time::Duration::ZERO)? {
                app.load();
                continue;
            }
        } else if !event_within(app.results_wait().unwrap_or(idle), stop, event::poll)? {
            // Only to see whether the results are judged.
            if app.results_wait().is_some() && woke.elapsed() < idle {
                continue;
            }
            woke = std::time::Instant::now();
            // Wake now and then to notice files changed on disk (an editor, a pull, an
            // agent).
            if link.is_none() {
                app.files_changed();
            }
            // Another project's file, which no server here watches either.
            app.look_at_opener();
            // The pins file, also with an MCP server: a stat (ADR 0032).
            if app.look_at_pins() {
                app.status = "pinned items changed elsewhere: ' lists them".into();
            }
            // So too whether a write was cut off, which need not change a file.
            if looked.elapsed() >= LOOK {
                looked = std::time::Instant::now();
                app.look_at_cut_off();
            }
            continue;
        }
        let action = match event::read()? {
            // Windows reports key releases too; act on presses only.
            Event::Key(key) if key.kind == KeyEventKind::Press => app.handle_key(key),
            Event::Mouse(m) => app.handle_mouse(m),
            _ => continue,
        };
        match action {
            Action::None => {}
            Action::Quit => return Ok(()),
            Action::Copy(text) => copy_to_clipboard(&text),
            Action::Mouse(on) => set_mouse(on),
            Action::Open(url) => {
                app.status = match crate::opener::open_url(&url) {
                    Ok(()) => format!("opened {url}"),
                    Err(e) => format!("error: {e:#}"),
                };
            }
            // Read at the top of the loop, after drawing.
            Action::Load => {}
            Action::EditField(e) => {
                set_mouse(false);
                ratatui::restore();
                let r = edit_in_editor(&e, |p| crate::editor::open(p, 1, 1));
                *terminal = ratatui::init();
                set_mouse(app.mouse);
                app.status = match r {
                    Ok((path, Some(v))) => match app.write_field(&e, &v, Some(&path)) {
                        // Refused (changed meanwhile, say): your text stays in its file.
                        said if said.starts_with("error") => said,
                        said => {
                            let _ = std::fs::remove_file(&path);
                            said
                        }
                    },
                    Ok((path, None)) => {
                        let _ = std::fs::remove_file(&path);
                        format!("{} {} unchanged", e.name, e.field)
                    }
                    Err(err) => format!("error: {err:#}"),
                };
            }
            Action::WriteText(e) => {
                set_mouse(false);
                ratatui::restore();
                let r = text_in_editor(&e, |p| crate::editor::open(p, 1, 1));
                *terminal = ratatui::init();
                set_mouse(app.mouse);
                app.status = match r {
                    Ok(t) => app.typed_text(&e, t),
                    Err(err) => format!("error: {err:#}"),
                };
            }
            Action::LikeText(e) => {
                set_mouse(false);
                ratatui::restore();
                let r =
                    typed_in_editor(&e.name, &e.kept, &e.start, |p| crate::editor::open(p, 1, 1));
                *terminal = ratatui::init();
                set_mouse(app.mouse);
                app.status = match r {
                    Ok(t) => app.like_text(&e, t),
                    Err(err) => format!("error: {err:#}"),
                };
            }
            Action::SplitText(e) => {
                set_mouse(false);
                ratatui::restore();
                let r =
                    typed_in_editor(&e.name, &e.kept, &e.start, |p| crate::editor::open(p, 1, 1));
                *terminal = ratatui::init();
                set_mouse(app.mouse);
                app.status = match r {
                    Ok(t) => app.split_text(&e, t),
                    Err(err) => format!("error: {err:#}"),
                };
            }
            Action::Edit(path, line, col) => {
                // Changes made outside before are theirs, not put down to your editing.
                app.files_changed();
                // Not another project's file at the same path, nor an empty one in its place.
                if let Err(e) = app.ws.still_there()
                    && e.gone.is_some()
                {
                    app.status = e.message;
                    continue;
                }
                let before = app.before_edit(&path);
                set_mouse(false);
                ratatui::restore();
                let r = crate::editor::open(&path, line, col);
                *terminal = ratatui::init();
                set_mouse(app.mouse);
                app.status = match r.and_then(|_| app.edited(&before)) {
                    Ok(said) => said,
                    Err(e) => format!("error: {e:#}"),
                };
            }
        }
    }
}

/// Edit a field's value in your editor, in a file of its own ([`own_file`]), `.md` for
/// Markdown, so the editor highlights it. Returns the file and the new value when it changed;
/// the caller removes the file once the value is written. An emptied file removes the field.
fn edit_in_editor(
    e: &app::FieldEdit,
    open: impl FnOnce(&std::path::Path) -> anyhow::Result<()>,
) -> anyhow::Result<(std::path::PathBuf, Option<String>)> {
    let start = if e.value.is_empty() {
        String::new()
    } else {
        format!("{}\n", e.value)
    };
    let ext = if e.markdown { "md" } else { "txt" };
    let path = own_file(&[&e.name, &e.field], ext, &start)?;
    let r = open(&path);
    let typed = std::fs::read_to_string(&path);
    match (r, typed) {
        (Ok(()), Ok(t)) => {
            let new = tyr_core::model::long_value(&t);
            Ok((path, (new != e.value).then_some(new)))
        }
        // Saved, then left with an error: what was typed is not thrown away.
        (Err(err), Ok(t)) if t != start => {
            anyhow::bail!("{err:#}; your text is kept in {}", path.display())
        }
        // Saved in another encoding, say: the file stays, with what was typed.
        (r, Err(err)) => {
            let failed = r.err().map_or(String::new(), |e| format!("{e:#}; "));
            anyhow::bail!(
                "{failed}cannot read what you saved: {err}; your text is kept in {}",
                path.display()
            )
        }
        (Err(err), Ok(_)) => {
            let _ = std::fs::remove_file(&path);
            Err(err)
        }
    }
}

/// What came of a text typed in your editor.
#[derive(Debug)]
pub(crate) struct Typed {
    pub path: std::path::PathBuf,
    /// As saved, without blank lines at either end; empty: nothing to write.
    pub text: String,
    /// Why the editor did not end well: nothing is written, the text is kept.
    pub failed: Option<String>,
}

/// Write a text for a heading or a document in your editor, in a file of its own, or in the
/// one a text refused before was kept in.
fn text_in_editor(
    e: &app::heading::TextEdit,
    open: impl FnOnce(&std::path::Path) -> anyhow::Result<()>,
) -> anyhow::Result<Typed> {
    typed_in_editor(&e.name, &e.kept, "", open)
}

/// Write a text for what `name` names in your editor, from `start` on in a file of its own, or
/// in the one it was `kept` in.
fn typed_in_editor(
    name: &str,
    kept: &Option<std::path::PathBuf>,
    start: &str,
    open: impl FnOnce(&std::path::Path) -> anyhow::Result<()>,
) -> anyhow::Result<Typed> {
    let path = match kept {
        Some(p) => p.clone(),
        None => own_file(&[name, "text"], "md", start)?,
    };
    let failed = open(&path).err().map(|err| format!("{err:#}"));
    let text = std::fs::read_to_string(&path)
        .map_err(|err| anyhow::anyhow!("cannot read {}: {err}", path.display()))?
        .trim_start_matches('\u{feff}')
        .replace("\r\n", "\n");
    let mut text = text.trim_end();
    while let Some((blank, rest)) = text.split_once('\n')
        && blank.trim().is_empty()
    {
        text = rest;
    }
    let text = text.to_string();
    Ok(Typed { path, text, failed })
}

/// A new file with `start` in it in tyr's runtime directory (readable by you only), named
/// after `parts`; never one that is there, which may keep a text that was refused.
fn own_file(parts: &[&str], ext: &str, start: &str) -> anyhow::Result<std::path::PathBuf> {
    use std::io::Write;
    let safe = |s: &&str| -> String {
        let mut out = String::new();
        for c in s.chars() {
            let keep = c.is_alphanumeric() || c == '-' || c == '_';
            let c = if keep { c } else { '_' };
            // A file's name has 255 bytes at most.
            if out.len() + c.len_utf8() > 80 {
                break;
            }
            out.push(c);
        }
        out
    };
    let dir = tyr_core::lock::runtime_dir()?.join("edit");
    std::fs::create_dir_all(&dir)?;
    let name = parts.iter().map(safe).collect::<Vec<_>>().join("-");
    let owner = file_owner();
    let mut n = 1;
    loop {
        let path = dir.join(match n {
            1 => format!("{name}-{owner}.{ext}"),
            n => format!("{name}-{owner}-{n}.{ext}"),
        });
        match std::fs::File::create_new(&path) {
            Ok(mut f) => {
                f.write_all(start.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => n += 1,
            Err(e) => return Err(e.into()),
        }
    }
}

/// Whose file it is, in its name: this process.
#[cfg(not(test))]
fn file_owner() -> String {
    std::process::id().to_string()
}

/// The tests run side by side in one process, each in a thread of its own: without the thread,
/// one could make a file by the very name that another has just seen removed.
#[cfg(test)]
fn file_owner() -> String {
    let thread = format!("{:?}", std::thread::current().id());
    let thread = thread.trim_matches(|c: char| !c.is_ascii_digit());
    format!("{}-t{thread}", std::process::id())
}

/// Ask the terminal to put `text` on the clipboard (OSC 52). Terminals that do not allow
/// it ignore the request.
fn copy_to_clipboard(text: &str) {
    use std::io::Write;
    let mut out = std::io::stdout();
    let _ = write!(out, "\x1b]52;c;{}\x07", base64(text.as_bytes()));
    let _ = out.flush();
}

/// Standard base64 with padding.
fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = (u32::from(b[0]) << 16) | (u32::from(b[1]) << 8) | u32::from(b[2]);
        for k in 0..4 {
            if k <= chunk.len() {
                out.push(ABC[((n >> (18 - 6 * k)) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests;
