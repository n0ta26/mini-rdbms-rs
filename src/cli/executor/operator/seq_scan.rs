use crate::access::{AccessMethod, TableScan};
use crate::catalog::{ColumnSchema, TableId, TableSchema};
use crate::cli::executor::{ExecutionRow, ExecutorResult, RowOperator};
use crate::storage::decode_row;

/// Sequentially scans every live slot in a table and decodes its row values.
pub struct SeqScan<'a> {
    schema: TableSchema,
    input: TableScan<'a>,
}

impl<'a> SeqScan<'a> {
    pub fn new<A>(access_method: &'a A, schema: TableSchema) -> ExecutorResult<Self>
    where
        A: AccessMethod + ?Sized,
    {
        let input = access_method.scan_table(schema.table_id())?;
        Ok(Self { schema, input })
    }
}

impl Iterator for SeqScan<'_> {
    type Item = ExecutorResult<ExecutionRow>;

    fn next(&mut self) -> Option<Self::Item> {
        self.input.next().map(|result| {
            let (record_id, row_bytes) = result?;
            let values = decode_row(&self.schema, &row_bytes)?;
            Ok(ExecutionRow::new(record_id, values))
        })
    }
}

impl RowOperator for SeqScan<'_> {
    fn table_id(&self) -> TableId {
        self.schema.table_id()
    }

    fn columns(&self) -> &[ColumnSchema] {
        self.schema.columns()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{AccessError, AccessResult, RecordId};
    use crate::catalog::{ColumnSchema, ColumnType, Value};
    use crate::storage::{RowCodecError, encode_row};

    struct MockAccessMethod {
        rows: Vec<(RecordId, Vec<u8>)>,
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

        fn scan_table(&self, _table_id: TableId) -> AccessResult<TableScan<'_>> {
            Ok(Box::new(self.rows.iter().cloned().map(Ok)))
        }
    }

    fn schema() -> TableSchema {
        TableSchema::new(
            10,
            "users",
            vec![
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(2, "name", ColumnType::Text, true, None),
            ],
        )
        .expect("schema should be valid")
    }

    #[test]
    fn returns_record_ids_with_decoded_values() {
        let schema = schema();
        let rows = vec![
            (
                RecordId::new(3, 1),
                encode_row(&schema, &[Value::Int64(7), Value::Text("Alice".to_owned())])
                    .expect("failed to encode first row"),
            ),
            (
                RecordId::new(4, 0),
                encode_row(&schema, &[Value::Int64(8), Value::Null])
                    .expect("failed to encode second row"),
            ),
        ];
        let access_method = MockAccessMethod { rows };

        let result = SeqScan::new(&access_method, schema)
            .expect("failed to open sequential scan")
            .collect::<ExecutorResult<Vec<_>>>()
            .expect("failed to scan rows");

        assert_eq!(
            result,
            vec![
                ExecutionRow::new(
                    RecordId::new(3, 1),
                    vec![Value::Int64(7), Value::Text("Alice".to_owned())],
                ),
                ExecutionRow::new(RecordId::new(4, 0), vec![Value::Int64(8), Value::Null],),
            ]
        );
    }

    #[test]
    fn propagates_row_decode_errors() {
        let schema = schema();
        let access_method = MockAccessMethod {
            rows: vec![(RecordId::new(3, 1), vec![0; 4])],
        };
        let result = SeqScan::new(&access_method, schema)
            .expect("failed to open sequential scan")
            .next()
            .expect("scan should return the malformed row");

        assert!(matches!(
            result,
            Err(crate::cli::executor::ExecutorError::RowCodec(
                RowCodecError::RowTooShort { .. }
            ))
        ));
    }
}
