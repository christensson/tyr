//! Which Chrome the browser tests start; `cargo xtask verify --web` leaves them out, and says
//! so, where there is none.

use std::path::PathBuf;

/// Chrome's own programs, in the order tried in PATH. Not `chromium`: on Ubuntu that is a snap,
/// which sees a `/tmp` of its own and so never the profile it is given.
const NAMES: [&str; 2] = ["google-chrome", "google-chrome-stable"];

/// The program that `TYR_CHROME` names, else the first of [`NAMES`] there is; the error says
/// where it was looked for.
pub fn program() -> Result<PathBuf, String> {
    if let Some(p) = std::env::var_os("TYR_CHROME") {
        let p = PathBuf::from(p);
        let missing = format!("no Chrome: TYR_CHROME names {}, no file", p.display());
        return p.is_file().then_some(p).ok_or(missing);
    }
    let path = std::env::var_os("PATH").unwrap_or_default();
    let named = |n: &str| {
        std::env::split_paths(&path)
            .map(|d| d.join(n))
            .find(|p| p.is_file())
    };
    NAMES.into_iter().find_map(named).ok_or_else(|| {
        let names = NAMES.join(", ");
        format!("no Chrome: none of {names} is in PATH, and TYR_CHROME names none")
    })
}
