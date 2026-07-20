use crate::access::RecordId;
use crate::catalog::TableId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionOutput {
    CreatedTable { table_id: TableId },
    Inserted { record_id: RecordId },
    Selected { record: Vec<u8> },
    Deleted { affected_rows: usize },
}
