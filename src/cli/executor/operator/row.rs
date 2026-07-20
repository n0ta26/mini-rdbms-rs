use crate::access::RecordId;
use crate::catalog::{ColumnSchema, TableId, Value};
use crate::cli::executor::ExecutorResult;

/// A decoded table row flowing between execution operators.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExecutionRow {
    record_id: RecordId,
    values: Vec<Value>,
}

impl ExecutionRow {
    pub fn new(record_id: RecordId, values: Vec<Value>) -> Self {
        Self { record_id, values }
    }

    pub const fn record_id(&self) -> RecordId {
        self.record_id
    }

    pub fn values(&self) -> &[Value] {
        &self.values
    }

    pub fn into_parts(self) -> (RecordId, Vec<Value>) {
        (self.record_id, self.values)
    }
}

/// A lazy source of decoded rows that can be composed with other operators.
pub trait RowOperator: Iterator<Item = ExecutorResult<ExecutionRow>> {
    fn table_id(&self) -> TableId;

    fn columns(&self) -> &[ColumnSchema];
}
