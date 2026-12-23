//! The user's configuration, `tyr-config.yml`: settings of the person running tyr (such as
//! their editor), as opposed to the project's model. A frontend concern, so it lives here
//! and not in `tyr-core`.
//!
//! Where the file is, first match:
//! 1. `$TYR_CONFIG`;
//! 2. Windows: `%APPDATA%\tyr\tyr-config.yml`;
//! 3. macOS: `$XDG_CONFIG_HOME/tyr/tyr-config.yml`, or `~/.config/tyr/tyr-config.yml` when it
//!    exists, else `~/Library/Application Support/tyr/tyr-config.yml`;
//! 4. Linux, WSL and other Unix: `$XDG_CONFIG_HOME/tyr/tyr-config.yml`, else
//!    `~/.config/tyr/tyr-config.yml`.
//!
//! In WSL tyr is a Linux program, so it uses the Linux location; a Windows editor started
//! from WSL gets Windows paths (see `editor.windows_paths`).

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

pub const FILE_NAME: &str = "tyr-config.yml";

/// The environment variable naming where external projects are for one session:
/// `ID=PATH` entries, separated like `PATH`.
pub const PROJECTS_ENV: &str = "TYR_PROJECTS";

static LOCATIONS: std::sync::OnceLock<tyr_core::resolver::Locations> = std::sync::OnceLock::new();

/// Where external projects are, as this user and this run say: `overrides` (from the
/// command line) first, then `TYR_PROJECTS`, and the user's `tyr-projects.yml` beside the
/// config file. Fails for a malformed entry.
pub fn build_locations(
    overrides: &[String],
    skip: bool,
) -> tyr_core::Result<tyr_core::resolver::Locations> {
    let mut l = tyr_core::resolver::Locations {
        user_registry: path().and_then(|p| {
            p.parent()
                .map(|d| d.join(tyr_core::resolver::PROJECTS_FILE))
        }),
        skip,
        ..Default::default()
    };
    for o in overrides {
        l.add_override(o)?;
    }
    if let Some(v) = std::env::var_os(PROJECTS_ENV) {
        for entry in std::env::split_paths(&v) {
            let entry = entry.to_string_lossy();
            if !entry.trim().is_empty() {
                l.add_override(&entry)
                    .map_err(|e| tyr_core::err!(InvalidInput, "{PROJECTS_ENV}: {}", e.message))?;
            }
        }
    }
    Ok(l)
}

/// Set the locations every workspace of this process is opened with.
pub fn set_locations(l: tyr_core::resolver::Locations) {
    tyr_core::resolver::set_default(l.clone());
    let _ = LOCATIONS.set(l);
}

/// The locations set for this process, else those of the environment alone.
pub fn locations() -> tyr_core::resolver::Locations {
    LOCATIONS
        .get()
        .cloned()
        .unwrap_or_else(|| build_locations(&[], false).unwrap_or_default())
}

/// A commented starter file, written by `tyr config --init`.
pub const TEMPLATE: &str = r#"# tyr user configuration (tyr-config.yml). Settings for you, not for a project.

editor:
  # The command that opens a file at a line. Placeholders: {file}, {line}, {column}.
  # A string is split into words like a shell would (quotes group), but no shell runs;
  # a list gives the words directly. Without {file}, the file is appended (with the line
  # for editors tyr knows). Without this setting: $VISUAL, then $EDITOR, then vi (notepad
  # on Windows).
  # command: code --wait --goto {file}:{line}:{column}
  # command: nvim +{line} {file}
  # command: ["C:\\Program Files\\Notepad++\\notepad++.exe", "-n{line}", "{file}"]

  # In WSL: give {file} as a Windows path (wslpath -w) to Windows editors.
  # auto: for programs ending in .exe; always; never.
  # windows_paths: auto

tui:
  # Whether the terminal UI starts with the mouse on: click links and rows, the wheel
  # scrolls. While it is on, hold Shift (Option on macOS) to select text with the mouse.
  # M turns it on and off while the TUI runs; tyr tui --no-mouse starts without it.
  # mouse: true

webui:
  # The port tyr webui serves on; without it, a free one (a second tyr webui for the same
  # project opens the running one either way).
  # port: 7878
  # The browser tyr webui opens, as a command (split like editor.command); without it,
  # $TYR_BROWSER, then $BROWSER, then the system's default browser.
  # browser: firefox --new-tab

watch:
  # The web UI, tyr mcp --port and the terminal UI look at the files with tags every 2 s
  # and walk through the whole tree every walk_every seconds (1 to 86400), to find a file
  # without tags that gained its first one in place. Files added, removed or renamed
  # show within 2 s either way; r in the terminal UI walks at once.
  # walk_every: 15
"#;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    /// `editor:` with only comments below it reads as null: the defaults.
    #[serde(default, deserialize_with = "null_is_default")]
    pub editor: EditorConfig,
    #[serde(default, deserialize_with = "null_is_default")]
    pub tui: TuiConfig,
    #[serde(default, deserialize_with = "null_is_default")]
    #[cfg_attr(not(feature = "webui"), allow(dead_code))]
    pub webui: WebuiConfig,
    #[serde(default, deserialize_with = "null_is_default")]
    pub watch: WatchConfig,
}

/// `watch:` settings: how the long-running UIs follow the files (ADR 0030).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WatchConfig {
    /// Seconds between walks through the whole tree (default 15, 1 to 86400).
    #[serde(default, deserialize_with = "seconds")]
    pub walk_every: Option<u64>,
}

/// How often the whole tree is walked unless `watch.walk_every` says otherwise.
pub const WALK_EVERY: u64 = 15;

/// The longest period `watch.walk_every` takes: a day.
pub const MAX_WALK_EVERY: u64 = 86_400;

impl WatchConfig {
    pub fn walk_every(&self) -> std::time::Duration {
        std::time::Duration::from_secs(self.walk_every.unwrap_or(WALK_EVERY))
    }
}

/// `watch.walk_every`: a whole number of seconds from 1 to a day; any other value is an
/// error naming the key.
fn seconds<'de, D>(d: D) -> std::result::Result<Option<u64>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Option::<serde_json::Value>::deserialize(d)?;
    match v {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(v) => match v.as_u64() {
            Some(n) if (1..=MAX_WALK_EVERY).contains(&n) => Ok(Some(n)),
            _ => Err(serde::de::Error::custom(format!(
                "watch.walk_every: a whole number of seconds from 1 to {MAX_WALK_EVERY}, not {v}"
            ))),
        },
    }
}

/// `webui:` settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(not(feature = "webui"), allow(dead_code))]
pub struct WebuiConfig {
    /// The port `tyr webui` serves on; a free one without it.
    pub port: Option<u16>,
    /// The browser command `tyr webui` opens; else `$TYR_BROWSER`, `$BROWSER`, the system's.
    pub browser: Option<String>,
}

/// `tui:` settings.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TuiConfig {
    /// Whether the TUI starts with the mouse on (default: true).
    pub mouse: Option<bool>,
}

impl TuiConfig {
    pub fn mouse(&self) -> bool {
        self.mouse.unwrap_or(true)
    }
}

fn null_is_default<'de, D, T>(d: D) -> std::result::Result<T, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de> + Default,
{
    Ok(Option::<T>::deserialize(d)?.unwrap_or_default())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EditorConfig {
    pub command: Option<CommandLine>,
    #[serde(default)]
    pub windows_paths: WindowsPaths,
}

/// A command as one string (split into words) or as a list of words.
#[derive(Debug, Clone, Deserialize)]
#[serde(untagged)]
pub enum CommandLine {
    Line(String),
    Words(Vec<String>),
}

impl CommandLine {
    pub fn words(&self) -> Result<Vec<String>> {
        let w = match self {
            CommandLine::Line(s) => split_words(s)?,
            CommandLine::Words(w) => w.clone(),
        };
        if w.first().is_none_or(|p| p.trim().is_empty()) {
            bail!("the editor command is empty");
        }
        Ok(w)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WindowsPaths {
    #[default]
    Auto,
    Always,
    Never,
}

/// The operating system, for choosing the config location.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Os {
    Windows,
    Mac,
    /// Linux, WSL and other Unix systems.
    Unix,
}

impl Os {
    pub fn current() -> Os {
        if cfg!(windows) {
            Os::Windows
        } else if cfg!(target_os = "macos") {
            Os::Mac
        } else {
            Os::Unix
        }
    }
}

/// Where the config file is looked for. `var` reads environment variables and `exists`
/// tests paths, so tests can stand in for any system. Returns the path to use: the first
/// that exists, else the preferred one (where `tyr config --init` writes).
pub fn locate(
    os: Os,
    var: &dyn Fn(&str) -> Option<String>,
    exists: &dyn Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let var = |k: &str| var(k).filter(|v| !v.trim().is_empty());
    if let Some(p) = var("TYR_CONFIG") {
        return Some(PathBuf::from(p));
    }
    let in_dir = |d: PathBuf| d.join("tyr").join(FILE_NAME);
    let home = var("HOME").map(PathBuf::from);
    let xdg = var("XDG_CONFIG_HOME").map(|d| in_dir(PathBuf::from(d)));
    let dot_config = home.as_ref().map(|h| in_dir(h.join(".config")));
    match os {
        Os::Windows => var("APPDATA")
            .map(|d| in_dir(PathBuf::from(d)))
            .or_else(|| {
                var("USERPROFILE").map(|h| in_dir(Path::new(&h).join("AppData").join("Roaming")))
            }),
        Os::Mac => {
            let library = home
                .as_ref()
                .map(|h| in_dir(h.join("Library").join("Application Support")));
            let candidates: Vec<PathBuf> = [xdg.clone(), dot_config, library.clone()]
                .into_iter()
                .flatten()
                .collect();
            candidates
                .iter()
                .find(|p| exists(p))
                .cloned()
                .or(xdg)
                .or(library)
        }
        Os::Unix => xdg.or(dot_config),
    }
}

/// The config file's path on this system.
pub fn path() -> Option<PathBuf> {
    locate(Os::current(), &|k| std::env::var(k).ok(), &|p| p.exists())
}

/// The configuration, and the file it came from when there is one. A missing file gives
/// the defaults; an unreadable or invalid one is an error naming it.
pub fn load() -> Result<(Config, Option<PathBuf>)> {
    let Some(p) = path() else {
        return Ok((Config::default(), None));
    };
    if !p.exists() {
        return Ok((Config::default(), Some(p)));
    }
    let text =
        std::fs::read_to_string(&p).with_context(|| format!("cannot read {}", p.display()))?;
    let c = parse(&text).with_context(|| format!("invalid {}", p.display()))?;
    Ok((c, Some(p)))
}

/// How often the long-running UIs walk the whole tree: `watch.walk_every`, else 15 s, also
/// when the file is invalid, as the UIs take its other settings (`tyr config` says why).
#[cfg_attr(not(any(feature = "tui", feature = "mcp-http")), allow(dead_code))]
pub fn walk_every() -> std::time::Duration {
    load().map_or(std::time::Duration::from_secs(WALK_EVERY), |(c, _)| {
        c.watch.walk_every()
    })
}

pub fn parse(text: &str) -> Result<Config> {
    if text
        .lines()
        .all(|l| l.trim().is_empty() || l.trim_start().starts_with('#'))
    {
        return Ok(Config::default());
    }
    let c: Config = serde_saphyr::from_str(text).map_err(|e| anyhow::anyhow!("{e}"))?;
    if let Some(cmd) = &c.editor.command {
        cmd.words()?;
    }
    Ok(c)
}

/// Split a command line into words: whitespace separates, `'…'` and `"…"` group (inside
/// double quotes `\"` and `\\` are escapes). Backslashes elsewhere are kept, for Windows
/// paths.
pub fn split_words(s: &str) -> Result<Vec<String>> {
    let mut words = Vec::new();
    let mut cur = String::new();
    let mut in_word = false;
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('\'') => break,
                        Some(x) => cur.push(x),
                        None => bail!("unclosed ' in editor command: {s}"),
                    }
                }
            }
            '"' => {
                in_word = true;
                loop {
                    match chars.next() {
                        Some('"') => break,
                        Some('\\') if matches!(chars.peek(), Some('"') | Some('\\')) => {
                            cur.push(chars.next().unwrap_or('\\'))
                        }
                        Some(x) => cur.push(x),
                        None => bail!("unclosed \" in editor command: {s}"),
                    }
                }
            }
            c if c.is_whitespace() => {
                if in_word {
                    words.push(std::mem::take(&mut cur));
                    in_word = false;
                }
            }
            c => {
                in_word = true;
                cur.push(c);
            }
        }
    }
    if in_word {
        words.push(cur);
    }
    Ok(words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn env(pairs: &[(&str, &str)]) -> impl Fn(&str) -> Option<String> {
        let m: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        move |k| m.get(k).cloned()
    }

    /// <tyr-item id="78ae5e28-e41f-47a4-a814-3a0d9fbe53c2" type="unittest">
    /// The config file is found per platform: TYR_CONFIG first, then APPDATA on Windows,
    /// XDG_CONFIG_HOME or ~/.config on Linux and WSL, and on macOS an existing ~/.config file
    /// before ~/Library/Application Support.
    /// <tyr-link type="verifies" target="f0b2bfdd-bac5-47d3-9524-81c57b778bdf"></tyr-link>
    /// </tyr-item>
    #[test]
    fn config_locations() {
        let none = |_: &Path| false;
        let p = |s: &str| Some(PathBuf::from(s));
        let e = env(&[("TYR_CONFIG", "/x/my.yml"), ("HOME", "/h")]);
        assert_eq!(locate(Os::Unix, &e, &none), p("/x/my.yml"));
        let e = env(&[("HOME", "/h")]);
        assert_eq!(
            locate(Os::Unix, &e, &none),
            p("/h/.config/tyr/tyr-config.yml")
        );
        let e = env(&[("HOME", "/h"), ("XDG_CONFIG_HOME", "/c")]);
        assert_eq!(locate(Os::Unix, &e, &none), p("/c/tyr/tyr-config.yml"));
        let e = env(&[("APPDATA", r"C:\Users\u\AppData\Roaming")]);
        assert_eq!(
            locate(Os::Windows, &e, &none),
            Some(
                Path::new(r"C:\Users\u\AppData\Roaming")
                    .join("tyr")
                    .join(FILE_NAME)
            )
        );
        let e = env(&[("HOME", "/Users/u")]);
        assert_eq!(
            locate(Os::Mac, &e, &none),
            p("/Users/u/Library/Application Support/tyr/tyr-config.yml")
        );
        let dot = |q: &Path| q == Path::new("/Users/u/.config/tyr/tyr-config.yml");
        assert_eq!(
            locate(Os::Mac, &e, &dot),
            p("/Users/u/.config/tyr/tyr-config.yml")
        );
        assert_eq!(locate(Os::Unix, &env(&[]), &none), None);
    }

    /// <tyr-item id="939bffa1-8305-492e-a3f9-76d30944d7a1" type="unittest">
    /// The config file parses a command as a string (split with quotes) or a list; comments
    /// only means defaults; unknown keys and empty commands are errors.
    /// <tyr-link type="verifies" target="b9a83248-5b50-412d-a7bf-33bd136f1219"></tyr-link>
    /// </tyr-item>
    #[test]
    fn config_parsing() {
        assert_eq!(
            split_words(r#"code --wait  "C:\Program Files\x.exe" 'a b' "q\"t""#).unwrap(),
            ["code", "--wait", r"C:\Program Files\x.exe", "a b", "q\"t"]
        );
        assert!(split_words("vi 'x").is_err());
        let c = parse("editor:\n  command: nvim +{line} {file}\n").unwrap();
        assert_eq!(
            c.editor.command.unwrap().words().unwrap(),
            ["nvim", "+{line}", "{file}"]
        );
        let c = parse("editor:\n  command: [a b, '{file}']\n  windows_paths: never\n").unwrap();
        assert_eq!(
            c.editor.command.unwrap().words().unwrap(),
            ["a b", "{file}"]
        );
        assert_eq!(c.editor.windows_paths, WindowsPaths::Never);
        assert!(parse(TEMPLATE).unwrap().editor.command.is_none());
        // tui: mouse, on unless set off.
        assert!(parse(TEMPLATE).unwrap().tui.mouse());
        assert!(!parse("tui:\n  mouse: false\n").unwrap().tui.mouse());
        assert!(parse("tui:\n  mice: false\n").is_err());
        assert!(parse("editor:\n  comand: vi\n").is_err());
        assert!(parse("editor:\n  command: ''\n").is_err());
    }

    /// <tyr-item id="c7e05b3d-8a1f-4c62-b9d4-2e6f0a8c5d17" type="unittest">
    /// `watch.walk_every` is 15 s unless set, takes a whole number of seconds up to a day,
    /// and refuses 0, more than a day, a negative number, a fraction or a word with an
    /// error naming the key.
    /// <tyr-link type="verifies" target="27b9779e-95d4-4bd4-8825-831c90ad179c"></tyr-link>
    /// <tyr-link type="verifies" target="fe1a4069-a220-495a-91fa-aefa0cf84f19"></tyr-link>
    /// </tyr-item>
    #[test]
    fn walk_every() {
        use std::time::Duration;
        assert_eq!(
            parse(TEMPLATE).unwrap().watch.walk_every(),
            Duration::from_secs(15)
        );
        assert_eq!(
            parse("watch:\n").unwrap().watch.walk_every(),
            Duration::from_secs(15)
        );
        let c = parse("watch:\n  walk_every: 60\n").unwrap();
        assert_eq!(c.watch.walk_every(), Duration::from_secs(60));
        for bad in ["0", "86401", "18446744073709551615", "-5", "1.5", "often"] {
            let e = parse(&format!("watch:\n  walk_every: {bad}\n")).unwrap_err();
            assert!(
                format!("{e:#}").contains("watch.walk_every"),
                "{bad}: {e:#}"
            );
        }
        assert!(parse("watch:\n  walk: 5\n").is_err());
    }
}
