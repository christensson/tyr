//! The error type of tyr-core.
//!
//! Every error has a [`ErrorKind`], so a frontend can react without parsing messages: the
//! CLI picks an exit status, the MCP server reports a tool error, a REST server would pick
//! an HTTP status (see `docs/architecture.md` for the mapping). The message is written for
//! people and is shown as is.

use std::fmt;

use serde::{Deserialize, Serialize};

/// What went wrong, independent of how a frontend reports it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, schemars::JsonSchema)]
#[serde(rename_all = "kebab-case")]
pub enum ErrorKind {
    /// No item, file or project matches (HTTP 404).
    NotFound,
    /// A reference matches more than one item (HTTP 409).
    Ambiguous,
    /// The request itself is malformed: bad argument, unknown name, bad query (HTTP 400).
    InvalidInput,
    /// Well-formed, but not allowed: by the model (wrong file type, path or link), or where
    /// tyr runs (the terminal UI without a terminal) (HTTP 422).
    NotAllowed,
    /// The request conflicts with the current state: duplicate value, file already exists,
    /// file changed underneath (HTTP 409).
    Conflict,
    /// A write was requested from a read-only workspace (HTTP 403).
    ReadOnly,
    /// Another writer held the project's write lock past the time limit (HTTP 503).
    Busy,
    /// The model file is missing or invalid (HTTP 500 for a server; a user error locally).
    Model,
    /// A project the model takes definitions from is not found or cannot be read
    /// ([`Error::missing`] names it); the model itself has no fault (HTTP 503).
    Unavailable,
    /// Reading or writing a file failed (HTTP 500).
    Io,
    /// A bug in tyr (HTTP 500).
    Internal,
}

impl ErrorKind {
    pub fn name(self) -> &'static str {
        match self {
            ErrorKind::NotFound => "not-found",
            ErrorKind::Ambiguous => "ambiguous",
            ErrorKind::InvalidInput => "invalid-input",
            ErrorKind::NotAllowed => "not-allowed",
            ErrorKind::Conflict => "conflict",
            ErrorKind::ReadOnly => "read-only",
            ErrorKind::Busy => "busy",
            ErrorKind::Model => "model",
            ErrorKind::Unavailable => "unavailable",
            ErrorKind::Io => "io",
            ErrorKind::Internal => "internal",
        }
    }

    pub const ALL: [ErrorKind; 11] = [
        ErrorKind::NotFound,
        ErrorKind::Ambiguous,
        ErrorKind::InvalidInput,
        ErrorKind::NotAllowed,
        ErrorKind::Conflict,
        ErrorKind::ReadOnly,
        ErrorKind::Busy,
        ErrorKind::Model,
        ErrorKind::Unavailable,
        ErrorKind::Io,
        ErrorKind::Internal,
    ];
}

/// Why the project a running front end opened is not in its folder any more, for now
/// ([`crate::model::index::still_in`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Gone {
    /// The folder is not there.
    Folder,
    /// The folder is there, without a model file.
    Model,
    /// The folder holds another project.
    Another,
}

impl Gone {
    /// The first words a UI says of it.
    pub fn headline(self) -> &'static str {
        match self {
            Gone::Folder => "The folder is gone.",
            Gone::Model => "The model file is gone.",
            Gone::Another => "The folder holds another project.",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, schemars::JsonSchema)]
pub struct Error {
    pub kind: ErrorKind,
    pub message: String,
    /// The projects the model takes definitions from that were not found or not read, each
    /// once: of kind [`ErrorKind::Unavailable`], and of [`ErrorKind::Model`] where the model
    /// has faults of its own too. The message names them.
    #[serde(skip)]
    pub missing: Vec<crate::model::shared::Missing>,
    /// The project that was opened is not in its folder any more: of kind
    /// [`ErrorKind::Model`].
    #[serde(skip)]
    pub gone: Option<Gone>,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

impl Error {
    /// Of an item that is not there: the key it was probably meant to be, as `; did you
    /// mean 'SW-1'?`, else nothing.
    pub fn near_key(&self) -> &str {
        self.message
            .find("; did you mean '")
            .map_or("", |at| &self.message[at..])
    }

    pub fn new(kind: ErrorKind, message: impl Into<String>) -> Error {
        Error {
            kind,
            message: message.into(),
            missing: Vec::new(),
            gone: None,
        }
    }

    /// Prefix the message with context, keeping the kind: `context: message`.
    pub fn context(mut self, context: impl fmt::Display) -> Error {
        self.message = format!("{context}: {}", self.message);
        self
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Error {
        let kind = match e.kind() {
            std::io::ErrorKind::NotFound => ErrorKind::NotFound,
            _ => ErrorKind::Io,
        };
        Error::new(kind, e.to_string())
    }
}

/// Add context to any error that converts into [`Error`].
pub trait Context<T> {
    fn context(self, context: impl fmt::Display) -> Result<T>;
    fn with_context<D: fmt::Display>(self, f: impl FnOnce() -> D) -> Result<T>;
}

impl<T, E: Into<Error>> Context<T> for std::result::Result<T, E> {
    fn context(self, context: impl fmt::Display) -> Result<T> {
        self.map_err(|e| e.into().context(context))
    }
    fn with_context<D: fmt::Display>(self, f: impl FnOnce() -> D) -> Result<T> {
        self.map_err(|e| e.into().context(f()))
    }
}

/// `err!(Kind, "format", args…)`: an [`Error`] of that kind.
#[macro_export]
macro_rules! err {
    ($kind:ident, $($arg:tt)*) => {
        $crate::Error::new($crate::ErrorKind::$kind, format!($($arg)*))
    };
}

/// `bail!(Kind, "format", args…)`: return an [`Error`] of that kind.
#[macro_export]
macro_rules! bail {
    ($kind:ident, $($arg:tt)*) => {
        return Err($crate::err!($kind, $($arg)*))
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// <tyr-item id="71580091-d040-45a1-b999-c81cb83f4a32" type="unittest">
    /// An error keeps its kind through added context and conversions and says the context
    /// first; each kind is written in JSON by its name.
    /// <tyr-link type="verifies" target="4e032bad-5c82-4203-a4cc-806ecb70e3fc"></tyr-link>
    /// </tyr-item>
    #[test]
    fn kinds_and_context() {
        let e: Error = std::io::Error::new(std::io::ErrorKind::NotFound, "gone").into();
        assert_eq!(e.kind, ErrorKind::NotFound);
        let r: Result<()> = Err(e);
        let e = r.context("cannot read a.md").unwrap_err();
        assert_eq!(e.to_string(), "cannot read a.md: gone");
        assert_eq!(e.kind, ErrorKind::NotFound);
        let f = || -> Result<()> { bail!(Conflict, "{} exists", "x") };
        assert_eq!(
            f().unwrap_err(),
            Error::new(ErrorKind::Conflict, "x exists")
        );
        assert_eq!(
            serde_json::to_value(ErrorKind::InvalidInput).unwrap(),
            "invalid-input"
        );
        for k in ErrorKind::ALL {
            assert_eq!(serde_json::to_value(k).unwrap(), k.name());
        }
    }
}
