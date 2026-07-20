use crate::access::RecordId;
use crate::catalog::{TableSchema, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EqualityFilter {
    pub column_id: u64,
    pub value: Value,
}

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
    SelectRows {
        schema: TableSchema,
        projection_column_ids: Vec<u64>,
        filter: Option<EqualityFilter>,
    },
    DeleteById {
        record_id: RecordId,
    },
    DeleteMatchingRows {
        schema: TableSchema,
        filter: EqualityFilter,
    },
}
