use crate::access::RecordId;
use crate::catalog::{TableSchema, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionPlan {
    CreateTable {
        schema: TableSchema,
    },
    Insert {
        record: Vec<u8>,
    },
    /// Inserts planner-normalized values in schema column order.
    InsertRow {
        schema: TableSchema,
        values: Vec<Value>,
    },
    SelectById {
        record_id: RecordId,
    },
    DeleteById {
        record_id: RecordId,
    },
}
