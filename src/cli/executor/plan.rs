use crate::access::RecordId;
use crate::catalog::TableSchema;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionPlan {
    CreateTable { schema: TableSchema },
    Insert { record: Vec<u8> },
    SelectById { record_id: RecordId },
    DeleteById { record_id: RecordId },
}
