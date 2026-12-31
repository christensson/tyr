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
    let mut lacks: Vec<String> = Vec::new();
    if a.readonly && !is.readonly {
        lacks.push("it changes files".into());
    }
    match is.mcp {
        // Of an MCP endpoint that isn't there, only that is said.
        false if a.mcp => lacks.push("it serves no MCP".into()),
        false => {}
        true => {
            for (asked, so, words) in [
                (a.mcp_readonly, is.mcp_readonly, "its MCP changes files"),
                (a.mcp_files, is.mcp_files, "its MCP is not in file mode"),
                (
                    a.write_externals,
                    is.write_externals,
                    "its MCP changes no external project",
                ),
            ] {
                if asked && !so {
                    lacks.push(words.into());
                }
            }
        }
    }
    let other_port = a.port.filter(|&p| p != 0 && p != port);
    if other_port.is_some() {
        lacks.push(format!("it is on port {port}"));
    }
    if a.host.is_some_and(|h| is.host != Some(h)) {
        let at = is.host.map_or("another address".into(), |h| h.to_string());
        lacks.push(format!("it listens on {at}"));
    }
    for h in &a.allowed_host {
        // A server lets in loopback's names, whatever it was started with.
        let always = ["localhost", "127.0.0.1", "::1", "[::1]"].contains(&h.as_str());
        if !always && !is.allowed_host.contains(h) {
            lacks.push(format!("it does not let in the host {h}"));
        }
    }
    if lacks.is_empty() {
        return None;
    }
    let why = match running {
        None => "started by an older tyr, which does not say how it serves".to_string(),
        Some(_) => format!("and {}", lacks.join(", and ")),
    };
    Some((why, again(a, &is, other_port)))
}

/// The flags of a web UI that serves as `a` asks and, in the rest, as the running one, `is`: one that
/// only read is never left out unsaid.
fn again(a: &WebuiCli, is: &Flags, port: Option<u16>) -> String {
    let writes = a.mcp_files || a.write_externals;
    let readonly = a.readonly || (is.readonly && !writes);
    let mcp_readonly = !readonly && (a.mcp_readonly || (is.mcp_readonly && !writes));
    let mut flags: Vec<String> = Vec::new();
    for (on, flag) in [
        (readonly, "--readonly"),
        (a.mcp || is.mcp, "--mcp"),
        (mcp_readonly, "--mcp-readonly"),
        (
            !readonly && !mcp_readonly && (a.mcp_files || is.mcp_files),
            "--mcp-files",
        ),
        (
            !readonly && (a.write_externals || is.write_externals),
            "--write-externals",
        ),
    ] {
        if on {
            flags.push(flag.into());
        }
    }
    flags.extend(port.map(|p| format!("--port {p}")));
    let local: IpAddr = std::net::Ipv4Addr::LOCALHOST.into();
    let host = a.host.or(is.host.filter(|h| *h != local));
    flags.extend(host.map(|h| format!("--host {h}")));
    let mut hosts: Vec<&String> = is.allowed_host.iter().collect();
    hosts.extend(
        a.allowed_host
            .iter()
            .filter(|h| !is.allowed_host.contains(h)),
    );
    flags.extend(hosts.iter().map(|h| format!("--allowed-host {h}")));
    let without = match (is.readonly && !readonly, is.mcp_readonly && writes) {
        (true, _) => ", without --readonly",
        (_, true) => ", without --mcp-readonly",
        _ => "",
    };
    format!("{}{without}", flags.join(" "))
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
    /// to start again, which keep what the running one was started with: one that only read is not
    /// started again as one that writes, unless a flag asks for a write, which is said. Where it serves so, however it was asked, and for a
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
        let lacks = |now: &str, running: &str, why: &str, again: &str| {
            assert_eq!(
                asked(now, running),
                Some((why.to_string(), again.to_string())),
                "{now} | {running}"
            );
            // They can be given together.
            webui(again.split(", without").next().unwrap());
        };
        let writes = "and it changes files";
        lacks("--readonly", "", writes, "--readonly");
        let agent_writes = "--mcp --mcp-files --write-externals";
        lacks("--readonly", agent_writes, writes, "--readonly --mcp");
        lacks(
            "--readonly",
            "--mcp --mcp-readonly",
            writes,
            "--readonly --mcp",
        );
        // A web UI that only reads is not started again as one that writes, unless that is asked.
        let none = "and it serves no MCP";
        lacks("--mcp", "--readonly", none, "--readonly --mcp");
        let port = "and it is on port 4000";
        lacks("--port 5000", "--readonly", port, "--readonly --port 5000");
        let not_files = "and its MCP is not in file mode";
        let files = "--mcp --mcp-files";
        lacks(
            files,
            "--readonly --mcp",
            not_files,
            "--mcp --mcp-files, without --readonly",
        );
        lacks(
            files,
            "--mcp --mcp-readonly",
            not_files,
            "--mcp --mcp-files, without --mcp-readonly",
        );
        let agent_reads = "--mcp --mcp-readonly";
        lacks(agent_reads, "", none, agent_reads);
        lacks(
            agent_reads,
            "--mcp",
            "and its MCP changes files",
            agent_reads,
        );
        let every = "--mcp --mcp-files --write-externals --port 5000";
        lacks(every, "", &format!("{none}, and it is on port 4000"), every);
        lacks(
            "--host 0.0.0.0 --allowed-host box",
            "--allowed-host other",
            "and it listens on 127.0.0.1, and it does not let in the host box",
            "--host 0.0.0.0 --allowed-host other --allowed-host box",
        );

        for (now, running) in [
            ("", ""),
            ("", "--readonly --mcp --port 4000"),
            ("--no-open SW-BRK-1", "--readonly"),
            ("--port 0", ""),
            ("--allowed-host localhost --allowed-host 127.0.0.1", ""),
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
