use std::collections::HashSet;

use crate::access::{AccessMethod, RecordId};
use crate::catalog::TableId;
use crate::cli::executor::{ExecutionOutput, ExecutorResult};

/// Deletes a materialized set of record IDs from one table.
pub struct DeleteRows {
    table_id: TableId,
    record_ids: Vec<RecordId>,
}

impl DeleteRows {
    pub fn new(table_id: TableId, record_ids: impl IntoIterator<Item = RecordId>) -> Self {
        Self {
            table_id,
            record_ids: record_ids.into_iter().collect(),
        }
    }

    /// Deletes each record at most once and reports the number of unique rows affected.
    pub fn execute<A>(self, access_method: &mut A) -> ExecutorResult<ExecutionOutput>
    where
        A: AccessMethod + ?Sized,
    {
        let mut deleted_record_ids = HashSet::with_capacity(self.record_ids.len());
        let mut affected_rows = 0;

        for record_id in self.record_ids {
            if !deleted_record_ids.insert(record_id) {
                continue;
            }

            access_method.delete_in_table(self.table_id, record_id)?;
            affected_rows += 1;
        }

        Ok(ExecutionOutput::Deleted { affected_rows })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{AccessError, AccessResult};

    #[derive(Default)]
    struct MockAccessMethod {
        deleted: Vec<(TableId, RecordId)>,
        fail_on: Option<RecordId>,
    }

    impl AccessMethod for MockAccessMethod {
        fn insert(&mut self, _record: &[u8]) -> AccessResult<RecordId> {
            Err(AccessError::TableOperationUnsupported {
                operation: "insert",
            })
        }

        fn read(&self, record_id: RecordId) -> AccessResult<Vec<u8>> {
            Err(AccessError::PageNotFound {
                page_id: record_id.page_id(),
            })
        }

        fn delete(&mut self, _record_id: RecordId) -> AccessResult<()> {
            Err(AccessError::TableOperationUnsupported {
                operation: "delete",
            })
        }

        fn delete_in_table(&mut self, table_id: TableId, record_id: RecordId) -> AccessResult<()> {
            if self.fail_on == Some(record_id) {
                return Err(AccessError::PageNotFound {
                    page_id: record_id.page_id(),
                });
            }

            self.deleted.push((table_id, record_id));
            Ok(())
        }
    }

    #[test]
    fn deletes_each_record_once_and_returns_the_affected_row_count() {
        let first = RecordId::new(2, 1);
        let second = RecordId::new(3, 0);
        let mut access_method = MockAccessMethod::default();

        let output = DeleteRows::new(TableId::new(10), [first, second, first])
            .execute(&mut access_method)
            .expect("failed to delete rows");

        assert_eq!(output, ExecutionOutput::Deleted { affected_rows: 2 });
        assert_eq!(
            access_method.deleted,
            vec![(TableId::new(10), first), (TableId::new(10), second)]
        );
    }

    #[test]
    fn returns_zero_for_an_empty_record_id_set() {
        let mut access_method = MockAccessMethod::default();

        let output = DeleteRows::new(TableId::new(10), [])
            .execute(&mut access_method)
            .expect("failed to execute empty delete");

        assert_eq!(output, ExecutionOutput::Deleted { affected_rows: 0 });
        assert!(access_method.deleted.is_empty());
    }

    #[test]
    fn propagates_access_errors_and_stops_deleting() {
        let first = RecordId::new(2, 1);
        let failing = RecordId::new(3, 0);
        let mut access_method = MockAccessMethod {
            fail_on: Some(failing),
            ..MockAccessMethod::default()
        };

        let result = DeleteRows::new(TableId::new(10), [first, failing, RecordId::new(4, 0)])
            .execute(&mut access_method);

        assert_eq!(
            result,
            Err(crate::cli::executor::ExecutorError::Access(
                AccessError::PageNotFound { page_id: 3 }
            ))
        );
        assert_eq!(access_method.deleted, vec![(TableId::new(10), first)]);
    }
}
