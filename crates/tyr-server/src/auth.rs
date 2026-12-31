//! Who is asking (ADR 0020). Locally there is one user: the one who started the server.
//! A browser logs in with a one-time code from the address the server printed, exchanged
//! for a session cookie; API clients send the server's bearer token. A multi-user service
//! implements [`Authenticator`] with its own sign-in and gives each principal its access.

use std::collections::HashSet;
use std::sync::Mutex;

use axum::http::{HeaderMap, header};
use tyr_core::api::Access;

use crate::hub::Project;

/// A signed-in user.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Principal {
    pub id: String,
    pub name: String,
}

impl Principal {
    /// The user who started the server, on this computer.
    pub fn local() -> Principal {
        Principal {
            id: "local".into(),
            name: "you".into(),
        }
    }

    /// An assistant reaching the server's MCP endpoint with its token.
    pub fn agent() -> Principal {
        Principal {
            id: "agent".into(),
            name: "the agent (MCP)".into(),
        }
    }
}

/// Tells who sent a request, and what they may do. Each authenticator owns its login
/// routes: [`LocalSession`]'s are `/auth` and the code exchange; another (an OIDC login,
/// say) brings its own redirect and callback.
pub trait Authenticator: Send + Sync {
    fn by_cookie(&self, headers: &HeaderMap) -> Option<Principal>;
    fn by_token(&self, token: &str) -> Option<Principal>;

    /// What `who` may do in a served project: by default what the server serves it for.
    /// The hub refuses a write when this is read-only ([`crate::By::access`]).
    fn access(&self, _who: &Principal, project: &Project) -> Access {
        project.access()
    }
}

/// The local user: one session cookie per port, one bearer token, one-time login codes.
pub struct LocalSession {
    port: u16,
    /// The bearer token API clients send; also written to the UI's registration.
    pub token: String,
    sessions: Mutex<HashSet<String>>,
    codes: Mutex<HashSet<String>>,
}

/// A random secret: 128 bits from the system's generator, as hex.
pub fn secret() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

impl LocalSession {
    pub fn new(port: u16) -> LocalSession {
        LocalSession {
            port,
            token: format!("{}{}", secret(), secret()),
            sessions: Mutex::new(HashSet::new()),
            codes: Mutex::new(HashSet::new()),
        }
    }

    /// The cookie's name: one per port, so two servers do not share a session.
    pub fn cookie_name(&self) -> String {
        format!("tyr-session-{}", self.port)
    }

    /// A code for one login.
    pub fn new_code(&self) -> String {
        let code = secret();
        self.codes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(code.clone());
        code
    }

    /// Use a code up: the new session's cookie value, or `None` for a used or unknown code.
    pub fn redeem(&self, code: &str) -> Option<String> {
        if !self
            .codes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .remove(code)
        {
            return None;
        }
        let session = format!("{}{}", secret(), secret());
        self.sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(session.clone());
        Some(session)
    }
}

impl Authenticator for LocalSession {
    fn by_cookie(&self, headers: &HeaderMap) -> Option<Principal> {
        let name = self.cookie_name();
        let sessions = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|v| v.to_str().ok())
            .flat_map(|v| v.split(';'))
            .filter_map(|c| c.trim().split_once('='))
            .any(|(k, v)| k == name && sessions.contains(v))
            .then(Principal::local)
    }

    fn by_token(&self, token: &str) -> Option<Principal> {
        (token == self.token).then(Principal::local)
    }
}

/// The agent's token for the MCP endpoint (`tyr mcp` printed it): a request bearing it is
/// [`Principal::agent`]. No cookie: a browser never reaches the agent's tools.
pub struct AgentToken {
    pub token: String,
}

impl Authenticator for AgentToken {
    fn by_cookie(&self, _headers: &HeaderMap) -> Option<Principal> {
        None
    }

    fn by_token(&self, token: &str) -> Option<Principal> {
        (token == self.token).then(Principal::agent)
    }
}

/// The bearer token of a request.
pub fn bearer(headers: &HeaderMap) -> Option<String> {
    headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .map(|t| t.trim().to_string())
}
