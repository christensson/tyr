//! What a `tyr webui` was started with, and whether one that runs already serves as a second one
//! is asked to: what the command line promises, above all `--readonly`, holds there or is refused.

use std::net::IpAddr;

use serde::{Deserialize, Serialize};

use crate::cli::WebuiCli;

/// How a web UI serves, as it tells a second `tyr webui`. A field an older tyr doesn't tell reads
/// as nothing promised.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Flags {
    pub readonly: bool,
    pub mcp: bool,
    pub mcp_readonly: bool,
    pub mcp_files: bool,
    pub write_externals: bool,
    pub host: Option<IpAddr>,
    pub allowed_host: Vec<String>,
}

impl Flags {
    /// How a web UI started with `a` serves: `--readonly` covers the assistant too.
    pub fn of(a: &WebuiCli) -> Flags {
        Flags {
            readonly: a.readonly,
            mcp: a.mcp,
            mcp_readonly: a.mcp && (a.mcp_readonly || a.readonly),
            mcp_files: a.mcp_files && !a.readonly,
            write_externals: a.write_externals,
            host: Some(a.host.unwrap_or(std::net::Ipv4Addr::LOCALHOST.into())),
            allowed_host: a.allowed_host.clone(),
        }
    }
}

/// Why the web UI that runs on `port`, started with `running` (`None`: one of an older tyr, which
/// doesn't say), does not serve as `a` asks, and the flags to start again with; `None` where it
/// does. A flag not given asks for nothing, nor does the port of the configuration.
pub fn differs(a: &WebuiCli, running: Option<&Flags>, port: u16) -> Option<(String, String)> {
    let is = running.cloned().unwrap_or_default();
    let mut lacks: Vec<(String, String)> = Vec::new();
    // Of an MCP endpoint that isn't there, only that is said.
    let of_mcp = |words: &str| match is.mcp {
        true => words.to_string(),
        false => String::new(),
    };
    for (asked, so, words, flag) in [
        (
            a.readonly,
            is.readonly,
            "it changes files".into(),
            "--readonly",
        ),
        (a.mcp, is.mcp, "it serves no MCP".into(), "--mcp"),
        (
            a.mcp_readonly,
            is.mcp_readonly,
            of_mcp("its MCP changes files"),
            "--mcp-readonly",
        ),
        (
            a.mcp_files,
            is.mcp_files,
            of_mcp("its MCP is not in file mode"),
            "--mcp-files",
        ),
        (
            a.write_externals,
            is.write_externals,
            of_mcp("its MCP changes no external project"),
            "--write-externals",
        ),
    ] {
        if asked && !so {
            lacks.push((words, flag.to_string()));
        }
    }
    if let Some(p) = a.port.filter(|&p| p != 0 && p != port) {
        lacks.push((format!("it is on port {port}"), format!("--port {p}")));
    }
    if let Some(h) = a.host.filter(|&h| is.host != Some(h)) {
        let on = (is.host).map_or_else(String::new, |on| format!("it listens on {on}"));
        lacks.push((on, format!("--host {h}")));
    }
    for h in (a.allowed_host.iter()).filter(|h| !is.allowed_host.contains(h)) {
        let words = format!("it does not let in the host {h}");
        lacks.push((words, format!("--allowed-host {h}")));
    }
    if lacks.is_empty() {
        return None;
    }
    let (words, flags): (Vec<String>, Vec<String>) = lacks.into_iter().unzip();
    let words: Vec<String> = words.into_iter().filter(|w| !w.is_empty()).collect();
    let why = match running {
        None => "started by an older tyr, which does not say how it serves".to_string(),
        Some(_) => format!("and {}", words.join(", and ")),
    };
    Some((why, flags.join(" ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn webui(args: &str) -> WebuiCli {
        let args = ["tyr", "webui"].into_iter().chain(args.split_whitespace());
        match crate::cli::Cli::try_parse_from(args).unwrap().command {
            crate::cli::Command::Webui(a) => a,
            _ => unreachable!(),
        }
    }

    /// <tyr-item id="d5cd177a-6d15-4e6a-b49b-9014cca91004" type="unittest">
    /// Each flag asked for that the web UI which runs was not started with is named, with the flags
    /// to start again: `--readonly` before all. Where it serves so, however it was asked, and for a
    /// flag not given, nothing is; one of an older tyr that does not say counts as not so.
    /// <tyr-link type="verifies" target="5ded177a-0d27-44d4-8ba6-7502ce45ff48"></tyr-link>
    /// </tyr-item>
    #[test]
    fn what_a_running_web_ui_lacks_is_named() {
        let asked = |now: &str, running: &str| {
            let is = Flags::of(&webui(running));
            // As it goes over HTTP.
            let is = serde_json::from_str(&serde_json::to_string(&is).unwrap()).unwrap();
            differs(&webui(now), Some(&is), 4000)
        };
        let lacks = |now: &str, running: &str, why: &str| {
            assert_eq!(
                asked(now, running),
                Some((why.to_string(), now.to_string())),
                "{now} | {running}"
            );
        };
        let writes = "and it changes files";
        lacks("--readonly", "", writes);
        lacks("--readonly", "--mcp --mcp-readonly", writes);
        lacks("--mcp", "--readonly", "and it serves no MCP");
        lacks("--mcp --mcp-readonly", "", "and it serves no MCP");
        let every = "--mcp --mcp-files --write-externals --port 5000";
        lacks(every, "", "and it serves no MCP, and it is on port 4000");
        lacks("--port 5000", "", "and it is on port 4000");
        lacks("--host 0.0.0.0", "", "and it listens on 127.0.0.1");
        lacks(
            "--allowed-host box",
            "--allowed-host other",
            "and it does not let in the host box",
        );
        assert_eq!(
            asked("--mcp --mcp-readonly", "--mcp"),
            Some(("and its MCP changes files".into(), "--mcp-readonly".into()))
        );
        assert_eq!(
            asked("--mcp --mcp-files --write-externals", "--readonly --mcp"),
            Some((
                "and its MCP is not in file mode, and its MCP changes no external project".into(),
                "--mcp-files --write-externals".into()
            ))
        );

        for (now, running) in [
            ("", ""),
            ("", "--readonly --mcp --port 4000"),
            ("--no-open SW-BRK-1", "--readonly"),
            ("--port 0", ""),
            ("--port 4000 --host 127.0.0.1", ""),
            ("--readonly --mcp --mcp-readonly", "--readonly --mcp"),
            ("--mcp --mcp-readonly", "--mcp --readonly"),
            ("--mcp", "--mcp --write-externals"),
            (
                "--allowed-host box",
                "--allowed-host other --allowed-host box",
            ),
        ] {
            assert_eq!(asked(now, running), None, "{now} | {running}");
        }

        let older = |now: &str| differs(&webui(now), None, 4000);
        assert_eq!(older("--port 4000"), None);
        let (why, again) = older("--readonly --mcp").unwrap();
        assert!(why.contains("older tyr"), "{why}");
        assert_eq!(again, "--readonly --mcp");
    }
}
