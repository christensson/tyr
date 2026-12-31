//! Opening a web link in the user's browser, from the TUI.
//!
//! `$TYR_BROWSER` or `$BROWSER` when set, else the platform's own opener: `xdg-open` on
//! Linux and the BSDs, `open` on macOS, and on Windows `rundll32 url.dll,FileProtocolHandler`,
//! which needs no shell (`cmd /c start` would split an address at `&`). The program runs
//! directly, never through a shell, detached from the terminal, and only http and https
//! addresses are opened.

use std::process::{Command, Stdio};

use anyhow::{Result, bail};
use tyr_core::model::WebLink;

use crate::config::split_words;

/// The program and its arguments that open `url` on `os` (as `std::env::consts::OS`
/// names it), given the environment.
pub fn command_for(
    os: &str,
    url: &str,
    var: &dyn Fn(&str) -> Option<String>,
) -> Result<Vec<String>> {
    if !WebLink::is_web_address(url) {
        bail!("not opened: '{url}' is not an http or https address");
    }
    for v in ["TYR_BROWSER", "BROWSER"] {
        if let Some(b) = var(v).filter(|s| !s.trim().is_empty()) {
            let mut words = split_words(&b)?;
            words.push(url.to_string());
            return Ok(words);
        }
    }
    let words: Vec<&str> = match os {
        "macos" => vec!["open", url],
        "windows" => vec!["rundll32", "url.dll,FileProtocolHandler", url],
        _ => vec!["xdg-open", url],
    };
    Ok(words.into_iter().map(str::to_string).collect())
}

/// Open `url` in the browser and return at once.
pub fn open_url(url: &str) -> Result<()> {
    let words = command_for(std::env::consts::OS, url, &|v| std::env::var(v).ok())?;
    let (program, args) = words.split_first().expect("a program");
    match Command::new(program)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
    {
        Ok(_) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            bail!("cannot open the link: {program} was not found; set BROWSER to your browser")
        }
        Err(e) => bail!("cannot open the link with {program}: {e}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="78ec1dff-e0b3-499f-9043-bf6cc8eee242" type="unittest">
    /// The browser is chosen from TYR_BROWSER, then BROWSER, else by platform: xdg-open,
    /// open, and rundll32 on Windows, with an address holding & passed whole as one
    /// argument; anything but an http or https address is refused; on Unix a real start
    /// through TYR_BROWSER receives the address.
    /// <tyr-link type="verifies" target="480bbc5b-23ee-4337-b1c5-e227cfdec7ed"></tyr-link>
    /// </tyr-item>
    #[test]
    fn browser_command() {
        let url = "https://example.com/a?x=1&y=2";
        let none = |_: &str| None;
        assert_eq!(command_for("linux", url, &none).unwrap(), ["xdg-open", url]);
        assert_eq!(
            command_for("freebsd", url, &none).unwrap(),
            ["xdg-open", url]
        );
        assert_eq!(command_for("macos", url, &none).unwrap(), ["open", url]);
        assert_eq!(
            command_for("windows", url, &none).unwrap(),
            ["rundll32", "url.dll,FileProtocolHandler", url]
        );
        let env = |v: &str| match v {
            "BROWSER" => Some("firefox --new-tab".to_string()),
            _ => None,
        };
        assert_eq!(
            command_for("linux", url, &env).unwrap(),
            ["firefox", "--new-tab", url]
        );
        let both = |v: &str| Some(format!("{v}-prog"));
        assert_eq!(
            command_for("windows", url, &both).unwrap(),
            ["TYR_BROWSER-prog", url]
        );
        for bad in [
            "file:///etc/passwd",
            "javascript:alert(1)",
            "https://a b",
            "C:\\x",
        ] {
            assert!(command_for("linux", bad, &none).is_err(), "{bad}");
        }

        #[cfg(unix)]
        {
            let d = tempfile::tempdir().unwrap();
            let got = d.path().join("got");
            let script = d.path().join("browser.sh");
            std::fs::write(
                &script,
                format!("#!/bin/sh\nprintf '%s' \"$1\" > '{}'\n", got.display()),
            )
            .unwrap();
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
            let words = command_for("linux", url, &|v| {
                (v == "TYR_BROWSER").then(|| script.display().to_string())
            })
            .unwrap();
            let status = Command::new(&words[0]).args(&words[1..]).status().unwrap();
            assert!(status.success());
            assert_eq!(std::fs::read_to_string(&got).unwrap(), url);
        }
    }
}
