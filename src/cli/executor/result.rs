use crate::access::RecordId;
use crate::catalog::{ColumnSchema, TableId, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionOutput {
    CreatedTable {
        table_id: TableId,
    },
    Inserted {
        record_id: RecordId,
    },
    Selected {
        record: Vec<u8>,
    },
    SelectedRows {
        columns: Vec<ColumnSchema>,
        rows: Vec<Vec<Value>>,
    },
    Deleted {
        affected_rows: usize,
    },
}
