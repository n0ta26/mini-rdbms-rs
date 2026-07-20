use crate::access::{AccessError, AccessResult, RecordId};
use crate::catalog::{TableId, TableSchema, TableStorageDescriptor};

pub type TableScan<'a> = Box<dyn Iterator<Item = AccessResult<(RecordId, Vec<u8>)>> + 'a>;

pub trait AccessMethod {
    fn create_table(&mut self, schema: &TableSchema) -> AccessResult<TableStorageDescriptor> {
        let _ = schema;
        Err(AccessError::TableOperationUnsupported {
            operation: "create_table",
        })
    }

    fn insert(&mut self, record: &[u8]) -> AccessResult<RecordId>;

    fn read(&self, record_id: RecordId) -> AccessResult<Vec<u8>>;

    fn delete(&mut self, record_id: RecordId) -> AccessResult<()>;

    fn insert_into(&mut self, table_id: TableId, record: &[u8]) -> AccessResult<RecordId> {
        let _ = (table_id, record);
        Err(AccessError::TableOperationUnsupported {
            operation: "insert_into",
        })
    }

    fn scan_table(&self, table_id: TableId) -> AccessResult<TableScan<'_>> {
        let _ = table_id;
        Err(AccessError::TableOperationUnsupported {
            operation: "scan_table",
        })
    }

    fn delete_in_table(&mut self, table_id: TableId, record_id: RecordId) -> AccessResult<()> {
        let _ = (table_id, record_id);
        Err(AccessError::TableOperationUnsupported {
            operation: "delete_in_table",
        })
    }
}
