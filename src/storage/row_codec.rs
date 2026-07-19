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
            Self::RowTooLarge => formatter.write_str("encoded row is too large"),
        }
    }
}

impl std::error::Error for RowCodecError {}
