use std::fmt;

use crate::catalog::ColumnType;

pub type RowCodecResult<T> = Result<T, RowCodecError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RowCodecError {
    TooFewValues {
        expected: usize,
        actual: usize,
    },
    TooManyValues {
        expected: usize,
        actual: usize,
    },
    TooManyColumns {
        actual: usize,
        maximum: usize,
    },
    NotNullViolation {
        column_index: usize,
        column_name: String,
    },
    TypeMismatch {
        column_index: usize,
        column_name: String,
        expected: ColumnType,
        actual: ColumnType,
    },
    ValueTooLarge {
        column_index: usize,
        column_name: String,
        length: usize,
        maximum: usize,
    },
    VariableOffsetTooLarge {
        column_index: usize,
        column_name: String,
        offset: usize,
        maximum: usize,
    },
    RowTooShort {
        minimum: usize,
        actual: usize,
    },
    UnsupportedVersion {
        expected: u16,
        actual: u16,
    },
    InvalidFlags {
        actual: u16,
    },
    ColumnCountMismatch {
        expected: usize,
        actual: u32,
    },
    InvalidReserved {
        actual: u64,
    },
    InvalidNullBitmapPadding {
        actual: u8,
    },
    InvalidBool {
        column_index: usize,
        column_name: String,
        actual: u8,
    },
    VariableValueOutOfBounds {
        column_index: usize,
        column_name: String,
        offset: usize,
        length: usize,
        payload_length: usize,
    },
    InvalidTextEncoding {
        column_index: usize,
        column_name: String,
    },
    RowTooLarge,
}

impl fmt::Display for RowCodecError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooFewValues { expected, actual } => write!(
                formatter,
                "too few row values: expected {expected}, got {actual}"
            ),
            Self::TooManyValues { expected, actual } => write!(
                formatter,
                "too many row values: expected {expected}, got {actual}"
            ),
            Self::TooManyColumns { actual, maximum } => write!(
                formatter,
                "too many columns for the row format: maximum {maximum}, got {actual}"
            ),
            Self::NotNullViolation {
                column_index,
                column_name,
            } => write!(
                formatter,
                "NULL is not allowed for column {column_index} ({column_name})"
            ),
            Self::TypeMismatch {
                column_index,
                column_name,
                expected,
                actual,
            } => write!(
                formatter,
                "type mismatch for column {column_index} ({column_name}): expected {expected:?}, got {actual:?}"
            ),
            Self::ValueTooLarge {
                column_index,
                column_name,
                length,
                maximum,
            } => write!(
                formatter,
                "value for column {column_index} ({column_name}) is too large: maximum {maximum} bytes, got {length}"
            ),
            Self::VariableOffsetTooLarge {
                column_index,
                column_name,
                offset,
                maximum,
            } => write!(
                formatter,
                "variable payload offset for column {column_index} ({column_name}) is too large: maximum {maximum}, got {offset}"
            ),
            Self::RowTooShort { minimum, actual } => write!(
                formatter,
                "row is too short: expected at least {minimum} bytes, got {actual}"
            ),
            Self::UnsupportedVersion { expected, actual } => write!(
                formatter,
                "unsupported row format version: expected {expected}, got {actual}"
            ),
            Self::InvalidFlags { actual } => {
                write!(
                    formatter,
                    "invalid row flags for format version 1: {actual}"
                )
            }
            Self::ColumnCountMismatch { expected, actual } => write!(
                formatter,
                "row column count does not match schema: expected {expected}, got {actual}"
            ),
            Self::InvalidReserved { actual } => write!(
                formatter,
                "invalid row reserved field for format version 1: {actual}"
            ),
            Self::InvalidNullBitmapPadding { actual } => write!(
                formatter,
                "unused NULL bitmap bits must be zero, got {actual:#010b}"
            ),
            Self::InvalidBool {
                column_index,
                column_name,
                actual,
            } => write!(
                formatter,
                "invalid boolean for column {column_index} ({column_name}): expected 0 or 1, got {actual}"
            ),
            Self::VariableValueOutOfBounds {
                column_index,
                column_name,
                offset,
                length,
                payload_length,
            } => write!(
                formatter,
                "variable value for column {column_index} ({column_name}) is out of bounds: offset {offset}, length {length}, payload length {payload_length}"
            ),
            Self::InvalidTextEncoding {
                column_index,
                column_name,
            } => write!(
                formatter,
                "text for column {column_index} ({column_name}) is not valid UTF-8"
            ),
            Self::RowTooLarge => formatter.write_str("encoded row is too large"),
        }
    }
}

impl std::error::Error for RowCodecError {}
