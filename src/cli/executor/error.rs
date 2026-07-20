use crate::access::AccessError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutorError {
    Access(AccessError),
    DuplicateTableName { table_name: String },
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
