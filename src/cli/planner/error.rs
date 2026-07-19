use crate::cli::binder::BinderError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannerError {
    Binding { source: BinderError },
    UnsupportedStatement { statement: &'static str },
    UnsupportedFilter { message: String },
    UnsatisfiableFilter { operation: &'static str },
    InvalidRecordIdLiteral { page_id: u64, slot_id: u64 },
}

impl From<BinderError> for PlannerError {
    fn from(source: BinderError) -> Self {
        Self::Binding { source }
    }
}

pub type PlannerResult<T> = Result<T, PlannerError>;
