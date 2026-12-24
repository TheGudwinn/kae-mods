use std::fmt;

/// Everything that can go wrong while reading a game file.
#[derive(Debug)]
pub enum Source2Error {
    Io(std::io::Error),
    /// The archive itself is damaged.
    Vpk(String),
    /// Neither the archive nor the ones behind it have this file.
    NotFound(String),
    /// The compiled file is damaged.
    Resource(String),
    Kv3(String),
    /// Intact, but of a kind this reader does not handle.
    UnsupportedFormat(String),
    Model(String),
    Animation(String),
}

pub type Result<T> = std::result::Result<T, Source2Error>;

impl fmt::Display for Source2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "cannot read the file: {e}"),
            Self::Vpk(m) => write!(f, "damaged archive: {m}"),
            Self::NotFound(m) => write!(f, "no such file in the archive: {m}"),
            Self::Resource(m) => write!(f, "damaged resource: {m}"),
            Self::Kv3(m) => write!(f, "damaged key-values: {m}"),
            Self::UnsupportedFormat(m) => write!(f, "unsupported format: {m}"),
            Self::Model(m) => write!(f, "cannot build the model: {m}"),
            Self::Animation(m) => write!(f, "cannot read the animation: {m}"),
        }
    }
}

impl std::error::Error for Source2Error {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for Source2Error {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}
