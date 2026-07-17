/// A scalar type supported by a table column.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnType {
    Int64,
    Bool,
    Text,
    Bytes,
}

/// A typed scalar value used across planning and execution boundaries.
///
/// `Null` has no intrinsic column type. Nullability is validated separately by
/// the column schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Null,
    Int64(i64),
    Bool(bool),
    Text(String),
    Bytes(Vec<u8>),
}

impl Value {
    /// Returns the value's type, or `None` when the value is `Null`.
    pub const fn column_type(&self) -> Option<ColumnType> {
        match self {
            Self::Null => None,
            Self::Int64(_) => Some(ColumnType::Int64),
            Self::Bool(_) => Some(ColumnType::Bool),
            Self::Text(_) => Some(ColumnType::Text),
            Self::Bytes(_) => Some(ColumnType::Bytes),
        }
    }

    /// Returns whether this value is `Null`.
    pub const fn is_null(&self) -> bool {
        matches!(self, Self::Null)
    }
}

impl ColumnType {
    /// Returns whether the value can be stored as this type.
    ///
    /// `Null` is type-compatible with every column type. Whether it is allowed
    /// in a specific column is determined by that column's nullability.
    pub fn is_compatible(self, value: &Value) -> bool {
        value
            .column_type()
            .is_none_or(|value_type| self == value_type)
    }
}
