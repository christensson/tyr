//! Opening a file at a line in the user's editor: from `tyr-config.yml`, else `$VISUAL`,
//! `$EDITOR`, else vi (notepad on Windows). Used by `tyr edit`, `tyr create --edit` and the
//! TUI. The editor runs directly, never through a shell.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};

use crate::config::{self, Config, WindowsPaths, split_words};

/// The editor command before the file is filled in, and where it came from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Editor {
    /// Program and arguments; may hold `{file}`, `{line}`, `{column}`.
    pub words: Vec<String>,
    /// "tyr-config.yml", "$VISUAL", "$EDITOR" or "default".
    pub source: String,
    pub windows_paths: WindowsPaths,
}

impl Editor {
    /// The editor to use given a configuration and environment variables.
    pub fn choose(config: &Config, var: &dyn Fn(&str) -> Option<String>) -> Result<Editor> {
        let windows_paths = config.editor.windows_paths;
        if let Some(c) = &config.editor.command {
            return Ok(Editor {
                words: c.words()?,
                source: config::FILE_NAME.into(),
                windows_paths,
            });
        }
        for v in ["VISUAL", "EDITOR"] {
            if let Some(e) = var(v).filter(|s| !s.trim().is_empty()) {
                return Ok(Editor {
                    words: split_words(&e)?,
                    source: format!("${v}"),
                    windows_paths,
                });
            }
        }
        Ok(Editor {
            words: vec![if cfg!(windows) { "notepad" } else { "vi" }.into()],
            source: "default".into(),
            windows_paths,
        })
    }

    /// The editor of this user and system.
    pub fn current() -> Result<Editor> {
        let (c, _) = config::load()?;
        Editor::choose(&c, &|k| std::env::var(k).ok())
    }

    /// The words to run for `file` (as the editor should see it) at `line` and `column`.
    pub fn argv(&self, file: &str, line: usize, column: usize) -> Vec<String> {
        let fill = |w: &str| {
            w.replace("{file}", file)
                .replace("{line}", &line.to_string())
                .replace("{column}", &column.to_string())
        };
        if self.words.iter().any(|w| w.contains("{file}")) {
            return self.words.iter().map(|w| fill(w)).collect();
        }
        let mut out = self.words.clone();
        let base = Path::new(&self.words[0])
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        // How editors tyr knows take a line; others just get the file.
        match base.as_str() {
            "vi" | "vim" | "nvim" | "gvim" | "nano" | "emacs" | "emacsclient" | "kak" | "micro"
            | "joe" | "mg" => {
                out.push(format!("+{line}"));
                out.push(file.into());
            }
            "code" | "code-insiders" | "codium" | "cursor" | "windsurf" => {
                if !out.iter().any(|a| a == "--wait" || a == "-w") {
                    out.push("--wait".into());
                }
                out.push("--goto".into());
                out.push(format!("{file}:{line}:{column}"));
            }
            "hx" | "helix" | "subl" | "zed" => out.push(format!("{file}:{line}:{column}")),
            "notepad++" => {
                out.push(format!("-n{line}"));
                out.push(file.into());
            }
            _ => out.push(file.into()),
        }
        out
    }

    /// Whether `{file}` must be a Windows path: in WSL, for a Windows program.
    pub fn wants_windows_path(&self, wsl: bool) -> bool {
        wsl && match self.windows_paths {
            WindowsPaths::Never => false,
            WindowsPaths::Always => true,
            WindowsPaths::Auto => self.words[0].to_lowercase().ends_with(".exe"),
        }
    }
}

/// Running inside WSL (Windows Subsystem for Linux).
pub fn in_wsl() -> bool {
    cfg!(target_os = "linux")
        && (std::env::var_os("WSL_DISTRO_NAME").is_some()
            || Path::new("/proc/sys/fs/binfmt_misc/WSLInterop").exists())
}

/// Open `path` at `line` (and `column`, both 1-based) and wait until the editor exits.
pub fn open(path: &Path, line: usize, column: usize) -> Result<()> {
    let ed = Editor::current()?;
    let mut file = path.to_string_lossy().into_owned();
    if ed.wants_windows_path(in_wsl()) {
        let out = Command::new("wslpath")
            .arg("-w")
            .arg(path)
            .output()
            .context("cannot run wslpath to give a Windows editor a Windows path")?;
        if out.status.success() {
            file = String::from_utf8_lossy(&out.stdout).trim().to_string();
        }
    }
    let argv = ed.argv(&file, line, column.max(1));
    let status = Command::new(&argv[0])
        .args(&argv[1..])
        .status()
        .with_context(|| format!("cannot start editor '{}' (from {})", argv[0], ed.source))?;
    if !status.success() {
        bail!("editor exited with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse;

    /// <tyr-item id="165ae0dd-fcd2-4941-88db-56909cdf6463" type="unittest">
    /// The editor comes from tyr-config.yml, else $VISUAL, else $EDITOR, else the default;
    /// placeholders take the file, line and column, and known editors get the line without
    /// them. In WSL, Windows programs get Windows paths unless configured otherwise.
    /// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
    /// <tyr-link type="verifies" target="f0b2bfdd-bac5-47d3-9524-81c57b778bdf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn editor_command() {
        let none = |_: &str| None;
        let vars = |k: &str| match k {
            "VISUAL" => Some("nvim -R".to_string()),
            "EDITOR" => Some("nano".to_string()),
            _ => None,
        };
        let cfg = parse("editor:\n  command: code -n --goto {file}:{line}:{column}\n").unwrap();
        let e = Editor::choose(&cfg, &vars).unwrap();
        assert_eq!(e.source, "tyr-config.yml");
        assert_eq!(e.argv("a.md", 3, 7), ["code", "-n", "--goto", "a.md:3:7"]);

        let e = Editor::choose(&Config::default(), &vars).unwrap();
        assert_eq!(e.source, "$VISUAL");
        assert_eq!(e.argv("a.md", 3, 1), ["nvim", "-R", "+3", "a.md"]);
        let e = Editor::choose(&Config::default(), &|k: &str| {
            (k == "EDITOR").then(|| "code".to_string())
        })
        .unwrap();
        assert_eq!(
            e.argv("a.md", 3, 2),
            ["code", "--wait", "--goto", "a.md:3:2"]
        );
        let e = Editor::choose(&Config::default(), &none).unwrap();
        assert_eq!(e.source, "default");
        let e = Editor::choose(&Config::default(), &|k: &str| {
            (k == "EDITOR").then(|| "ed".to_string())
        })
        .unwrap();
        assert_eq!(e.argv("a.md", 3, 2), ["ed", "a.md"]);

        let win = parse("editor:\n  command: notepad.exe\n").unwrap();
        let e = Editor::choose(&win, &none).unwrap();
        assert!(e.wants_windows_path(true));
        assert!(!e.wants_windows_path(false));
        let never = parse("editor:\n  command: notepad.exe\n  windows_paths: never\n").unwrap();
        assert!(
            !Editor::choose(&never, &none)
                .unwrap()
                .wants_windows_path(true)
        );
        let always =
            parse("editor:\n  command: ~/bin/win-editor\n  windows_paths: always\n").unwrap();
        assert!(
            Editor::choose(&always, &none)
                .unwrap()
                .wants_windows_path(true)
        );
    }
}
