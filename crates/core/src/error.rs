use std::fmt;

/// Workspace-wide error type. Tools map their failures into these variants
/// so the CLI can report them uniformly.
#[derive(Debug)]
pub enum ToolError {
    Io(std::io::Error),
    Parse(String),
    InvalidInput(String),
}

pub type Result<T> = std::result::Result<T, ToolError>;

impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ToolError::Io(e) => write!(f, "io error: {e}"),
            ToolError::Parse(msg) => write!(f, "parse error: {msg}"),
            ToolError::InvalidInput(msg) => write!(f, "invalid input: {msg}"),
        }
    }
}

impl std::error::Error for ToolError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ToolError::Io(e) => Some(e),
            _ => None,
        }
    }
}

impl From<std::io::Error> for ToolError {
    fn from(e: std::io::Error) -> Self {
        ToolError::Io(e)
    }
}
