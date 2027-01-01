//! What can go wrong while keeping files.

use std::path::{Path, PathBuf};
use std::{fmt, io};

/// The result of an operation on a home.
pub type Result<T> = std::result::Result<T, Error>;

/// Why an operation did not happen.
#[derive(Debug)]
pub enum Error {
    /// A file could not be read or written.
    Io(PathBuf, io::Error),
    /// Git could not read or write a repository.
    Git(String),
    /// The request breaks a rule. The first part is a short, stable name.
    Refused(&'static str, String),
}

impl Error {
    /// Names the file in an input or output error.
    pub fn io(path: &Path) -> impl FnOnce(io::Error) -> Self {
        let path = path.to_owned();
        move |error| Self::Io(path, error)
    }

    /// Wraps an error from Git.
    pub fn git(error: impl fmt::Display) -> Self {
        Self::Git(error.to_string())
    }

    /// A short, stable name for the problem.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Io(..) => "Io",
            Self::Git(_) => "Git",
            Self::Refused(code, _) => code,
        }
    }

    /// Whether the same request may work later. What breaks a rule never does.
    pub const fn may_pass(&self) -> bool {
        !matches!(self, Self::Refused(..))
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(path, error) => write!(f, "{}: {error}", path.display()),
            Self::Git(message) => write!(f, "git: {message}"),
            Self::Refused(code, message) => write!(f, "{code}: {message}"),
        }
    }
}

impl std::error::Error for Error {}
