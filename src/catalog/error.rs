use std::fmt;

pub type CatalogResult<T> = Result<T, CatalogError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogError {
    DuplicateTableName {
        table_name: String,
    },

    DuplicateColumnName {
        table_name: String,
        column_name: String,
    },

    EmptyColumns {
        table_name: String,
    },
}

impl fmt::Display for CatalogError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::DuplicateTableName { table_name } => {
                write!(formatter, "table name is already defined: {table_name}")
            }
            Self::DuplicateColumnName {
                table_name,
                column_name,
            } => write!(
                formatter,
                "column name is already defined in table {table_name}: {column_name}"
            ),
            Self::EmptyColumns { table_name } => {
                write!(
                    formatter,
                    "table must define at least one column: {table_name}"
                )
            }
        }
    }
}

impl std::error::Error for CatalogError {}
