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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_the_type_of_each_non_null_value() {
        let cases = [
            (Value::Null, None),
            (Value::Int64(-42), Some(ColumnType::Int64)),
            (Value::Bool(true), Some(ColumnType::Bool)),
            (Value::Text("mini-rdbms".to_owned()), Some(ColumnType::Text)),
            (Value::Bytes(vec![0, 1, 255]), Some(ColumnType::Bytes)),
        ];

        for (value, expected) in cases {
            assert_eq!(value.column_type(), expected, "value: {value:?}");
        }
    }

    #[test]
    fn detects_only_the_null_variant_as_null() {
        let cases = [
            (Value::Null, true),
            (Value::Int64(0), false),
            (Value::Bool(false), false),
            (Value::Text(String::new()), false),
            (Value::Bytes(Vec::new()), false),
        ];

        for (value, expected) in cases {
            assert_eq!(value.is_null(), expected, "value: {value:?}");
        }
    }

    #[test]
    fn checks_every_column_type_and_value_combination() {
        let column_types = [
            ColumnType::Int64,
            ColumnType::Bool,
            ColumnType::Text,
            ColumnType::Bytes,
        ];
        let cases = [
            (Value::Null, [true, true, true, true]),
            (Value::Int64(42), [true, false, false, false]),
            (Value::Bool(true), [false, true, false, false]),
            (Value::Text("value".to_owned()), [false, false, true, false]),
            (Value::Bytes(vec![1, 2, 3]), [false, false, false, true]),
        ];

        for (value, expected_results) in cases {
            for (column_type, expected) in column_types.into_iter().zip(expected_results) {
                assert_eq!(
                    column_type.is_compatible(&value),
                    expected,
                    "column type: {column_type:?}, value: {value:?}"
                );
            }
        }
    }
}
