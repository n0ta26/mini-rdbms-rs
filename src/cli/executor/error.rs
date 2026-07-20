use crate::access::AccessError;
use crate::catalog::{ColumnType, TableId};
use crate::storage::RowCodecError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutorError {
    Access(AccessError),
    DuplicateTableName {
        table_name: String,
    },
    RowCodec(RowCodecError),
    ColumnNotFound {
        table_id: TableId,
        column_id: u64,
    },
    PredicateTypeMismatch {
        column_id: u64,
        expected: ColumnType,
        actual: ColumnType,
    },
    Catalog {
        message: String,
    },
}

pub type ExecutorResult<T> = Result<T, ExecutorError>;

impl From<AccessError> for ExecutorError {
    fn from(error: AccessError) -> Self {
        match error {
            AccessError::DuplicateTableName { table_name } => {
                Self::DuplicateTableName { table_name }
            }
            error => Self::Access(error),
        }
    }
}

impl From<RowCodecError> for ExecutorError {
    fn from(error: RowCodecError) -> Self {
        Self::RowCodec(error)
    }
}
