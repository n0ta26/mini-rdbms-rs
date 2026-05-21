use std::fmt::{Display, Formatter};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ParserError {
    InvalidToken {
        position: usize,
        token: String,
    },
    InvalidNumber {
        position: usize,
        literal: String,
    },
    UnterminatedString {
        position: usize,
    },
    MissingArgument {
        position: usize,
        expected: &'static str,
    },
    UnexpectedToken {
        position: usize,
        expected: &'static str,
        found: String,
    },
    UnsupportedSyntax {
        position: usize,
        message: String,
    },
}

pub type ParserResult<T> = Result<T, ParserError>;

impl Display for ParserError {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        match self {
            ParserError::InvalidToken { position, token } => {
                write!(f, "invalid token '{token}' at byte offset {position}")
            }
            ParserError::InvalidNumber { position, literal } => {
                write!(
                    f,
                    "invalid number literal '{literal}' at byte offset {position}"
                )
            }
            ParserError::UnterminatedString { position } => {
                write!(f, "unterminated string starting at byte offset {position}")
            }
            ParserError::MissingArgument { position, expected } => {
                write!(f, "missing argument '{expected}' at byte offset {position}")
            }
            ParserError::UnexpectedToken {
                position,
                expected,
                found,
            } => {
                write!(
                    f,
                    "unexpected token '{found}', expected '{expected}' at byte offset {position}"
                )
            }
            ParserError::UnsupportedSyntax { position, message } => {
                write!(f, "unsupported syntax at byte offset {position}: {message}")
            }
        }
    }
}

impl std::error::Error for ParserError {}
