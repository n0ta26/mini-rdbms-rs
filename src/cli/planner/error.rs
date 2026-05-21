#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannerError {
    UnsupportedFilter { message: String },
    UnsatisfiableFilter { operation: &'static str },
    InvalidRecordIdLiteral { page_id: u64, slot_id: u64 },
}

pub type PlannerResult<T> = Result<T, PlannerError>;
