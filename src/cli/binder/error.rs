use std::fmt;

pub type BinderResult<T> = Result<T, BinderError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BinderError {
    UnknownTable {
        table_name: String,
    },
    UnknownColumn {
        table_name: String,
        column_name: String,
    },
    AmbiguousColumn {
        column_name: String,
        table_names: Vec<String>,
    },
}

impl fmt::Display for BinderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownTable { table_name } => {
                write!(formatter, "unknown table: {table_name}")
            }
            Self::UnknownColumn {
                table_name,
                column_name,
            } => write!(
                formatter,
                "unknown column in table {table_name}: {column_name}"
            ),
            Self::AmbiguousColumn {
                column_name,
                table_names,
            } => write!(
                formatter,
                "ambiguous column {column_name} found in tables: {}",
                table_names.join(", ")
            ),
        }
    }
}

impl std::error::Error for BinderError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describes_ambiguous_column_with_candidate_tables() {
        let error = BinderError::AmbiguousColumn {
            column_name: "id".to_owned(),
            table_names: vec!["accounts".to_owned(), "orders".to_owned()],
        };

        assert_eq!(
            error.to_string(),
            "ambiguous column id found in tables: accounts, orders"
        );
    }
}
