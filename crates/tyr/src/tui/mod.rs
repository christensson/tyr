//! `tyr tui`: browse items and walk their links.

pub mod app;
pub mod fuzzy;
pub mod ui;

use std::path::Path;

use anyhow::{Context, Result};
use ratatui::crossterm::event::{self, Event, KeyEventKind};

use app::{Action, App};
use tyr_core::api::Workspace;

pub fn run(ws: Workspace, start: Option<&str>) -> Result<()> {
    let mut app = App::new(ws, start)?;
    let mut terminal = ratatui::init();
    let result = event_loop(&mut terminal, &mut app);
    ratatui::restore();
    result
}

fn event_loop(terminal: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    loop {
        terminal.draw(|f| ui::draw(f, app))?;
        // Windows reports key releases too; act on presses only.
        let Event::Key(key) = event::read()? else {
            continue;
        };
        if key.kind != KeyEventKind::Press {
            continue;
        }
        match app.handle_key(key) {
            Action::None => {}
            Action::Quit => return Ok(()),
            Action::Edit(path, line) => {
                ratatui::restore();
                let r = open_editor(&path, line);
                *terminal = ratatui::init();
                app.status = match r.and_then(|_| app.reload()) {
                    Ok(()) => "rescanned after editing".into(),
                    Err(e) => format!("error: {e:#}"),
                };
            }
        }
    }
}

/// Open `path` at `line` in `$VISUAL` / `$EDITOR` (notepad on Windows, vi elsewhere). The
/// command is split on whitespace and run directly, not through a shell.
pub fn open_editor(path: &Path, line: usize) -> Result<()> {
    let editor = std::env::var("VISUAL")
        .ok()
        .filter(|s| !s.trim().is_empty())
        .or_else(|| {
            std::env::var("EDITOR")
                .ok()
                .filter(|s| !s.trim().is_empty())
        })
        .unwrap_or_else(|| {
            if cfg!(windows) {
                "notepad".into()
            } else {
                "vi".into()
            }
        });
    let mut parts = editor.split_whitespace();
    let prog = parts.next().context("empty editor command")?;
    let mut cmd = std::process::Command::new(prog);
    cmd.args(parts);
    let base = Path::new(prog)
        .file_stem()
        .map(|s| s.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let p = path.to_string_lossy();
    match base.as_str() {
        "vi" | "vim" | "nvim" | "nano" | "emacs" | "emacsclient" | "kak" | "micro" | "joe"
        | "mg" => {
            cmd.arg(format!("+{line}")).arg(path);
        }
        "code" | "code-insiders" | "codium" | "cursor" => {
            cmd.arg("--wait").arg("-g").arg(format!("{p}:{line}"));
        }
        "hx" | "helix" | "subl" | "zed" => {
            cmd.arg(format!("{p}:{line}"));
        }
        _ => {
            cmd.arg(path);
        }
    }
    let status = cmd
        .status()
        .with_context(|| format!("cannot start editor '{prog}'"))?;
    if !status.success() {
        anyhow::bail!("editor exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::app::{Mode, Side, Split};
    use super::*;
    use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

    fn key(c: KeyCode) -> KeyEvent {
        KeyEvent::new(c, KeyModifiers::NONE)
    }

    fn typed(app: &mut App, s: &str) {
        for c in s.chars() {
            app.handle_key(key(KeyCode::Char(c)));
        }
    }

    fn example() -> (tempfile::TempDir, App) {
        let d = tempfile::tempdir().unwrap();
        copy_dir(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/brake"),
            d.path(),
        );
        let s = Workspace::open(d.path(), tyr_core::api::Access::ReadWrite).unwrap();
        let app = App::new(s, Some("SYS-BRK-1")).unwrap();
        (d, app)
    }

    fn copy_dir(from: &Path, to: &Path) {
        std::fs::create_dir_all(to).unwrap();
        for e in std::fs::read_dir(from).unwrap() {
            let e = e.unwrap();
            let t = to.join(e.file_name());
            if e.file_type().unwrap().is_dir() {
                copy_dir(&e.path(), &t);
            } else {
                std::fs::copy(e.path(), t).unwrap();
            }
        }
    }

    fn focused_key(app: &App) -> String {
        let it = app.ws.item(app.focus.unwrap());
        tyr_core::graph::item_key(app.ws.project(), it).unwrap_or_else(|| it.title.clone())
    }

    /// <tyr-item id="cc8ced13-6e55-4dd6-999d-e4c4995aec7e" type="unittest">
    /// Walk to a downstream item and back.
    /// <tyr-link type="verifies" target="9d6c778d-ad2c-447c-84e1-6ee65f1aa507"/>
    /// </tyr-item>
    #[test]
    fn walk_down_and_back() {
        let (_d, mut app) = example();
        assert_eq!(focused_key(&app), "SYS-BRK-1");
        assert!(app.up.is_empty());
        assert_eq!(app.down.len(), 2); // SW-BRK-1 refines, test verifies
        assert_eq!(app.active, Side::Down);
        app.handle_key(key(KeyCode::Right));
        assert_eq!(focused_key(&app), "SW-BRK-1");
        // Walking back up selects where we came from.
        app.handle_key(key(KeyCode::Left));
        assert_eq!(focused_key(&app), "SYS-BRK-1");
        app.handle_key(key(KeyCode::Backspace));
        assert_eq!(focused_key(&app), "SW-BRK-1");
    }

    /// <tyr-item id="3ba75e81-be21-4d55-b9a7-a4c69529ffa5" type="unittest">
    /// Fuzzy search jumps to an item; the split toggles.
    /// <tyr-link type="verifies" target="d36be524-9bd4-49d4-9c3e-49ffad76c1a6"/>
    /// </tyr-item>
    #[test]
    fn search_and_split() {
        let (_d, mut app) = example();
        app.handle_key(key(KeyCode::Char('/')));
        typed(&mut app, "light output");
        match &app.mode {
            Mode::Search(p) => assert!(p.current().unwrap().label.contains("SW-BRK-2")),
            _ => panic!("not searching"),
        }
        app.handle_key(key(KeyCode::Enter));
        assert_eq!(focused_key(&app), "SW-BRK-2");
        app.handle_key(key(KeyCode::Char('s')));
        assert_eq!(app.split, Split::Vertical);
    }

    /// <tyr-item id="1cbd176b-73b1-450c-b23b-6aa012512a9f" type="unittest">
    /// Add a link and create a child item from the TUI.
    /// <tyr-link type="verifies" target="fd63be0d-3a64-4d5c-a51d-06bae7abbf89"/>
    /// </tyr-item>
    #[test]
    fn add_link_and_create_child() {
        let (_d, mut app) = example();
        // From SW-BRK-2, link to SYS-BRK-1: refines is the only specific type, but
        // `relates` is also allowed, so a type is asked for.
        app.handle_key(key(KeyCode::Char('/')));
        typed(&mut app, "SW-BRK-2");
        app.handle_key(key(KeyCode::Enter));
        app.handle_key(key(KeyCode::Char('a')));
        typed(&mut app, "SYS-BRK-1");
        app.handle_key(key(KeyCode::Enter));
        match &app.mode {
            Mode::Wizard(w) => match &w.prompt {
                super::app::Prompt::Pick(p) => assert_eq!(p.current().unwrap().value, "refines"),
                _ => panic!("expected a link type picker"),
            },
            _ => panic!("expected wizard, status {}", app.status),
        }
        app.handle_key(key(KeyCode::Enter));
        assert!(app.status.starts_with("linked refines"), "{}", app.status);
        assert!(
            app.up
                .iter()
                .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-1")
        );

        // New child of SYS-BRK-2: a sw_req refining it, in the software file.
        app.handle_key(key(KeyCode::Char('/')));
        typed(&mut app, "SYS-BRK-2");
        app.handle_key(key(KeyCode::Enter));
        app.handle_key(key(KeyCode::Char('c')));
        typed(&mut app, "sw_req refines");
        app.handle_key(key(KeyCode::Enter)); // type + link
        match &app.mode {
            Mode::Wizard(w) => match &w.prompt {
                super::app::Prompt::Input(i) => {
                    assert_eq!(i.value, "requirements/software/brake-sw.md")
                }
                _ => panic!("expected file input"),
            },
            _ => panic!("expected wizard, status {}", app.status),
        }
        app.handle_key(key(KeyCode::Enter)); // file
        typed(&mut app, "Light test mode");
        app.handle_key(key(KeyCode::Enter)); // title
        typed(&mut app, "SW-BRK-7");
        app.handle_key(key(KeyCode::Enter)); // key
        typed(&mut app, "B");
        app.handle_key(key(KeyCode::Enter)); // asil (picker)
        assert!(app.status.starts_with("created"), "{}", app.status);
        assert_eq!(focused_key(&app), "SW-BRK-7");
        assert!(
            app.up
                .iter()
                .any(|e| focused_key_of(&app, e.item) == "SYS-BRK-2")
        );
        let diags = tyr_core::check::check(app.ws.project(), app.ws.graph());
        assert!(
            diags
                .iter()
                .all(|d| d.code == tyr_core::diagnostic::Code::MissingIncomingLink),
            "{diags:?}"
        );
    }

    fn focused_key_of(app: &App, i: usize) -> String {
        let it = app.ws.item(i);
        tyr_core::graph::item_key(app.ws.project(), it).unwrap_or_default()
    }

    /// <tyr-item id="2bfa7be6-cb70-4c74-a205-c3f4c60ebdbf" type="unittest">
    /// The screen renders the focused item with upstream and downstream panels.
    /// <tyr-link type="verifies" target="9d6c778d-ad2c-447c-84e1-6ee65f1aa507"/>
    /// </tyr-item>
    #[test]
    fn renders() {
        let (_d, mut app) = example();
        let backend = ratatui::backend::TestBackend::new(120, 30);
        let mut term = ratatui::Terminal::new(backend).unwrap();
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        for want in [
            "Upstream",
            "Downstream (2)",
            "SYS-BRK-1",
            "Brake on pedal press",
            "refines ← SW-BRK-1",
        ] {
            assert!(text.contains(want), "missing {want}");
        }
        app.handle_key(key(KeyCode::Char('?')));
        term.draw(|f| ui::draw(f, &app)).unwrap();
        let text: String = term
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(text.contains("fuzzy search"));
    }
}
