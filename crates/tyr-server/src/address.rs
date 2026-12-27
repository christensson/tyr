//! Where a server is reached: the address a browser or a client on this machine uses, for
//! every line that prints one and for the programs that find a running server.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

/// The address of a server that listens on one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Address {
    /// Where a program on this machine connects: the address listened on, or loopback when
    /// that is every address.
    pub connect: SocketAddr,
    /// The host and port of its URLs, one that the server's `Host` check takes.
    pub host: String,
}

impl Address {
    /// Of a server listening on `listen` that lets in the hosts `allowed` (as
    /// `--allowed-host` gives them). Its own address where that check takes it: always
    /// loopback, another when it is allowed; else the first host allowed, one of loopback's
    /// only where there is no other.
    pub fn new(listen: SocketAddr, allowed: &[String]) -> Address {
        let ip = match listen.ip().to_canonical() {
            IpAddr::V4(a) if a.is_unspecified() => Ipv4Addr::LOCALHOST.into(),
            // Not 127.0.0.1: on Windows such a socket takes IPv6 only.
            IpAddr::V6(a) if a.is_unspecified() => Ipv6Addr::LOCALHOST.into(),
            ip => ip,
        };
        let connect = SocketAddr::new(ip, listen.port());
        let own = connect.to_string();
        let hosts: Vec<String> = (allowed.iter())
            .map(|h| with_port(h, listen.port()))
            .collect();
        let host = if ip.is_loopback() || hosts.contains(&own) {
            own
        } else {
            (hosts.iter().find(|h| !is_loopback(h)).or(hosts.first()))
                .cloned()
                .unwrap_or(own)
        };
        Address { connect, host }
    }

    /// As a registration has it; `None` when it is none.
    pub fn read(connect: &str, host: &str) -> Option<Address> {
        Some(Address {
            connect: connect.parse().ok()?,
            host: host.to_string(),
        })
    }

    /// Whether its URLs lead there from this machine: not where the only names let in are
    /// loopback's and it listens elsewhere (a tunnel ends there).
    pub fn opens_here(&self) -> bool {
        self.connect.ip().is_loopback() || !is_loopback(&self.host)
    }

    /// `path` (starting with `/`) there.
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{path}", self.host)
    }

    /// The address that logs a browser in with the one-time `code` and goes on to `next`.
    pub fn login_url(&self, code: &str, next: &str) -> String {
        self.url(&format!("/auth?code={code}&next={next}"))
    }

    /// What to add in words when the URL does not name the address listened on.
    pub fn listening(&self) -> String {
        if self.connect.to_string() == self.host {
            String::new()
        } else {
            format!(", listening on {}", self.connect)
        }
    }
}

/// Whether `host`, with its port, is a name of loopback.
fn is_loopback(host: &str) -> bool {
    let name = host.rsplit_once(':').map_or("", |(n, _)| n);
    let bare = name.trim_start_matches('[').trim_end_matches(']');
    name == "localhost" || bare.parse::<IpAddr>().is_ok_and(|a| a.is_loopback())
}

/// An allowed host as a browser's `Host` header has it: in lower case, an IPv6 address in
/// brackets, with the port unless it gives its own.
fn with_port(host: &str, port: u16) -> String {
    let host = host.to_ascii_lowercase();
    let bare = (host.strip_prefix('[').and_then(|h| h.strip_suffix(']'))).unwrap_or(&host);
    match bare.parse::<Ipv6Addr>() {
        Ok(a) => SocketAddr::new(a.into(), port).to_string(),
        Err(_) if host.contains(':') && !host.ends_with(']') => host,
        Err(_) => format!("{host}:{port}"),
    }
}

/// The host as the user wrote it, with the port unless it gives its own: what a client that
/// doesn't rewrite it sends.
fn as_written(host: &str, port: u16) -> String {
    if host.contains(':') && !host.ends_with(']') {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// The hosts a server at `address` lets in: loopback's names, its own address on loopback,
/// and those allowed.
pub(crate) fn hosts(address: &Address, allowed: &[String]) -> Vec<String> {
    let port = address.connect.port();
    let mut hosts = vec![
        format!("127.0.0.1:{port}"),
        format!("localhost:{port}"),
        format!("[::1]:{port}"),
    ];
    if address.connect.ip().is_loopback() {
        hosts.push(address.connect.to_string());
    }
    for h in allowed {
        hosts.push(with_port(h, port));
        let written = as_written(h, port);
        if !hosts.contains(&written) {
            hosts.push(written);
        }
    }
    hosts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="013cbe3d-c311-4255-b8ff-f7a1b23b7b30" type="unittest">
    /// A server's URLs name the address it listens on: a loopback address as it is, for all
    /// addresses loopback's of the same family (also written as IPv4 in IPv6), another only
    /// when its `Host` is let in, else the first host allowed, with the address listened on
    /// said beside it; one that only loopback's names reach through a tunnel does not open
    /// here. What is printed is always a host the server lets in, and a loopback address
    /// is let in only by the server listening on it.
    /// <tyr-link type="verifies" target="aefe026c-e036-40fa-a917-3f0f3938b36f"></tyr-link>
    /// </tyr-item>
    #[test]
    fn urls_name_where_it_listens() {
        for (listen, allowed, connect, host, here) in [
            (
                "127.0.0.1:80",
                &[][..],
                "127.0.0.1:80",
                "127.0.0.1:80",
                true,
            ),
            ("127.0.0.2:81", &[], "127.0.0.2:81", "127.0.0.2:81", true),
            (
                "127.0.0.2:81",
                &["box"],
                "127.0.0.2:81",
                "127.0.0.2:81",
                true,
            ),
            ("[::1]:81", &[], "[::1]:81", "[::1]:81", true),
            ("0.0.0.0:81", &["box"], "127.0.0.1:81", "127.0.0.1:81", true),
            ("[::]:81", &["box"], "[::1]:81", "[::1]:81", true),
            (
                "[::ffff:0.0.0.0]:81",
                &["box"],
                "127.0.0.1:81",
                "127.0.0.1:81",
                true,
            ),
            (
                "10.0.0.5:81",
                &["box", "10.0.0.5"],
                "10.0.0.5:81",
                "10.0.0.5:81",
                true,
            ),
            ("10.0.0.5:81", &["box", "b2"], "10.0.0.5:81", "box:81", true),
            (
                "10.0.0.5:81",
                &["box:9000"],
                "10.0.0.5:81",
                "box:9000",
                true,
            ),
            (
                "[fd00::5]:81",
                &["fd00::5"],
                "[fd00::5]:81",
                "[fd00::5]:81",
                true,
            ),
            (
                "[fd00::5]:81",
                &["[fd00::5]"],
                "[fd00::5]:81",
                "[fd00::5]:81",
                true,
            ),
            (
                "10.0.0.5:81",
                &["localhost"],
                "10.0.0.5:81",
                "localhost:81",
                false,
            ),
            (
                "10.0.0.5:81",
                &["localhost", "Box"],
                "10.0.0.5:81",
                "box:81",
                true,
            ),
            (
                "[fd00::5]:81",
                &["[FD00:0::5]"],
                "[fd00::5]:81",
                "[fd00::5]:81",
                true,
            ),
            ("10.0.0.5:81", &["::1"], "10.0.0.5:81", "[::1]:81", false),
        ] {
            let allowed: Vec<String> = allowed.iter().map(|s| s.to_string()).collect();
            let a = Address::new(listen.parse().unwrap(), &allowed);
            assert_eq!(a.connect.to_string(), connect, "{listen} {allowed:?}");
            assert_eq!(a.host, host, "{listen} {allowed:?}");
            assert_eq!(a.opens_here(), here, "{listen} {allowed:?}");
            assert_eq!(a.listening().is_empty(), connect == host, "{listen}");
            assert!(
                hosts(&a, &allowed).contains(&a.host),
                "{listen} {allowed:?}"
            );
            assert_eq!(Address::read(connect, host), Some(a));
        }
        let lets_in = |listen: &str, allowed: &[String]| {
            hosts(&Address::new(listen.parse().unwrap(), allowed), allowed)
        };
        let own = "127.0.0.2:81".to_string();
        assert!(!lets_in("127.0.0.1:81", &[]).contains(&own));
        let lan = lets_in("10.0.0.5:81", &["box".to_string()]);
        assert_eq!(lan, ["127.0.0.1:81", "localhost:81", "[::1]:81", "box:81"]);
        let written = lets_in("10.0.0.5:81", &["Box".to_string()]);
        assert_eq!(written[3..], ["box:81", "Box:81"]);
        assert_eq!(Address::read("elsewhere", "box:81"), None);
    }
}
