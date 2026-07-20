use crate::access::{AccessMethod, PageAccessor, RelationHeapAccessMethod};
use crate::catalog::{Catalog, CatalogRepository, TableStorageRegistry};
use crate::cli::executor::{
    DeleteRows, ExecutionOutput, ExecutionPlan, ExecutorError, ExecutorResult, FilterEq,
    Projection, SeqScan,
};
use crate::page::PageManager;
use crate::storage::encode_row;

pub trait Executor {
    fn execute(&mut self, plan: ExecutionPlan) -> ExecutorResult<ExecutionOutput>;
}

pub trait CatalogExecutor: Executor {
    fn load_catalog(&self) -> ExecutorResult<Catalog>;
}

pub struct AccessMethodExecutor<A>
where
    A: AccessMethod,
{
    access_method: A,
}

impl<A> AccessMethodExecutor<A>
where
    A: AccessMethod,
{
    pub fn new(access_method: A) -> Self {
        Self { access_method }
    }

    pub fn access_method(&self) -> &A {
        &self.access_method
    }

    pub fn access_method_mut(&mut self) -> &mut A {
        &mut self.access_method
    }
}

impl<A> Executor for AccessMethodExecutor<A>
where
    A: AccessMethod,
{
    fn execute(&mut self, plan: ExecutionPlan) -> ExecutorResult<ExecutionOutput> {
        match plan {
            ExecutionPlan::CreateTable { schema } => {
                let table_id = schema.table_id();
                self.access_method.create_table(&schema)?;
                Ok(ExecutionOutput::CreatedTable { table_id })
            }
            ExecutionPlan::Insert { record } => {
                let record_id = self.access_method.insert(&record)?;
                Ok(ExecutionOutput::Inserted { record_id })
            }
            ExecutionPlan::InsertRow { schema, values } => {
                let record = encode_row(&schema, &values)?;
                let record_id = self.access_method.insert_into(schema.table_id(), &record)?;
                Ok(ExecutionOutput::Inserted { record_id })
            }
            ExecutionPlan::SelectById { record_id } => {
                let record = self.access_method.read(record_id)?;
                Ok(ExecutionOutput::Selected { record })
            }
            ExecutionPlan::SelectRows {
                schema,
                projection_column_ids,
                filter,
            } => {
                let scan = SeqScan::new(&self.access_method, schema)?;

                match filter {
                    Some(filter) => Projection::new(
                        FilterEq::new(scan, filter.column_id, filter.value)?,
                        projection_column_ids,
                    )?
                    .execute(),
                    None => Projection::new(scan, projection_column_ids)?.execute(),
                }
            }
            ExecutionPlan::DeleteById { record_id } => {
                self.access_method.delete(record_id)?;
                Ok(ExecutionOutput::Deleted { affected_rows: 1 })
            }
            ExecutionPlan::DeleteMatchingRows { schema, filter } => {
                let record_ids = FilterEq::new(
                    SeqScan::new(&self.access_method, schema.clone())?,
                    filter.column_id,
                    filter.value,
                )?
                .map(|result| result.map(|row| row.record_id()))
                .collect::<ExecutorResult<Vec<_>>>()?;

                DeleteRows::new(schema.table_id(), record_ids).execute(&mut self.access_method)
            }
        }
    }
}

impl<A, P, R> CatalogExecutor for AccessMethodExecutor<RelationHeapAccessMethod<A, P, R>>
where
    A: PageAccessor,
    P: PageManager,
    R: CatalogRepository + TableStorageRegistry,
{
    fn load_catalog(&self) -> ExecutorResult<Catalog> {
        let tables = self
            .access_method
            .storage_registry()
            .load_all_tables()
            .map_err(|error| ExecutorError::Catalog {
                message: error.to_string(),
            })?;

        Catalog::from_tables(tables).map_err(|error| ExecutorError::Catalog {
            message: error.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{AccessError, RecordId};
    use crate::catalog::{
        ColumnSchema, ColumnType, TableId, TableSchema, TableStorageDescriptor, Value,
    };
    use crate::storage::{RowCodecError, decode_row};

    #[derive(Debug, Default)]
    struct MockAccessMethod {
        next_slot_id: u16,
        records: Vec<(RecordId, Vec<u8>)>,
        tables: Vec<TableSchema>,
        inserted_table_ids: Vec<TableId>,
    }

    impl MockAccessMethod {
        fn new() -> Self {
            Self::default()
        }
    }

    impl AccessMethod for MockAccessMethod {
        fn create_table(
            &mut self,
            schema: &TableSchema,
        ) -> crate::access::AccessResult<TableStorageDescriptor> {
            if self
                .tables
                .iter()
                .any(|table| table.table_name() == schema.table_name())
            {
                return Err(AccessError::DuplicateTableName {
                    table_name: schema.table_name().to_owned(),
                });
            }

            self.tables.push(schema.clone());
            Ok(TableStorageDescriptor::new(schema.table_id(), 0))
        }

        fn insert(&mut self, record: &[u8]) -> crate::access::AccessResult<RecordId> {
            let record_id = RecordId::new(0, self.next_slot_id);
            self.next_slot_id += 1;

            self.records.push((record_id, record.to_vec()));

            Ok(record_id)
        }

        fn insert_into(
            &mut self,
            table_id: TableId,
            record: &[u8],
        ) -> crate::access::AccessResult<RecordId> {
            let record_id = self.insert(record)?;
            self.inserted_table_ids.push(table_id);
            Ok(record_id)
        }

        fn read(&self, record_id: RecordId) -> crate::access::AccessResult<Vec<u8>> {
            self.records
                .iter()
                .find(|(id, _)| *id == record_id)
                .map(|(_, record)| record.clone())
                .ok_or(AccessError::PageNotFound {
                    page_id: record_id.page_id(),
                })
        }

        fn delete(&mut self, record_id: RecordId) -> crate::access::AccessResult<()> {
            let before = self.records.len();
            self.records.retain(|(id, _)| *id != record_id);

            if self.records.len() == before {
                return Err(AccessError::PageNotFound {
                    page_id: record_id.page_id(),
                });
            }

            Ok(())
        }
    }

    fn users_schema() -> TableSchema {
        TableSchema::new(
            10,
            "users",
            vec![ColumnSchema::new(1, "id", ColumnType::Int64, false, None)],
        )
        .expect("schema should be valid")
    }

    #[test]
    fn execute_create_table_returns_created_table_id() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());
        let schema = users_schema();

        let result = executor
            .execute(ExecutionPlan::CreateTable {
                schema: schema.clone(),
            })
            .expect("failed to execute create table plan");

        assert_eq!(
            result,
            ExecutionOutput::CreatedTable {
                table_id: schema.table_id()
            }
        );
        assert_eq!(executor.access_method().tables, vec![schema]);
    }

    #[test]
    fn execute_create_table_maps_duplicate_name_error() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());
        let schema = users_schema();
        executor
            .execute(ExecutionPlan::CreateTable {
                schema: schema.clone(),
            })
            .expect("failed to execute initial create table plan");

        let result = executor.execute(ExecutionPlan::CreateTable { schema });

        assert_eq!(
            result,
            Err(crate::cli::executor::ExecutorError::DuplicateTableName {
                table_name: "users".to_owned()
            })
        );
    }

    #[test]
    fn execute_insert_returns_inserted_record_id() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let result = executor
            .execute(ExecutionPlan::Insert {
                record: b"hello".to_vec(),
            })
            .expect("failed to execute insert plan");

        assert_eq!(
            result,
            ExecutionOutput::Inserted {
                record_id: RecordId::new(0, 0)
            }
        );
    }

    #[test]
    fn execute_insert_row_encodes_values_for_the_target_relation() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());
        let schema = users_schema();

        let result = executor
            .execute(ExecutionPlan::InsertRow {
                schema: schema.clone(),
                values: vec![Value::Int64(7)],
            })
            .expect("failed to execute insert row plan");

        assert_eq!(
            result,
            ExecutionOutput::Inserted {
                record_id: RecordId::new(0, 0)
            }
        );
        assert_eq!(
            executor.access_method().inserted_table_ids,
            vec![schema.table_id()]
        );
        assert_eq!(
            decode_row(&schema, &executor.access_method().records[0].1)
                .expect("failed to decode inserted row"),
            vec![Value::Int64(7)]
        );
    }

    #[test]
    fn execute_insert_row_rechecks_not_null_constraints() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let result = executor.execute(ExecutionPlan::InsertRow {
            schema: users_schema(),
            values: vec![Value::Null],
        });

        assert_eq!(
            result,
            Err(crate::cli::executor::ExecutorError::RowCodec(
                RowCodecError::NotNullViolation {
                    column_index: 0,
                    column_name: "id".to_owned(),
                }
            ))
        );
        assert!(executor.access_method().records.is_empty());
    }

    #[test]
    fn execute_insert_row_rechecks_value_types() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let result = executor.execute(ExecutionPlan::InsertRow {
            schema: users_schema(),
            values: vec![Value::Text("7".to_owned())],
        });

        assert_eq!(
            result,
            Err(crate::cli::executor::ExecutorError::RowCodec(
                RowCodecError::TypeMismatch {
                    column_index: 0,
                    column_name: "id".to_owned(),
                    expected: ColumnType::Int64,
                    actual: ColumnType::Text,
                }
            ))
        );
        assert!(executor.access_method().records.is_empty());
    }

    #[test]
    fn execute_select_by_id_returns_record() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let inserted = executor
            .execute(ExecutionPlan::Insert {
                record: b"hello".to_vec(),
            })
            .expect("failed to execute insert plan");

        let record_id = match inserted {
            ExecutionOutput::Inserted { record_id } => record_id,
            _ => panic!("expected inserted output"),
        };

        let result = executor
            .execute(ExecutionPlan::SelectById { record_id })
            .expect("failed to execute select plan");

        assert_eq!(
            result,
            ExecutionOutput::Selected {
                record: b"hello".to_vec()
            }
        );
    }

    #[test]
    fn execute_delete_by_id_removes_record() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let inserted = executor
            .execute(ExecutionPlan::Insert {
                record: b"hello".to_vec(),
            })
            .expect("failed to execute insert plan");

        let record_id = match inserted {
            ExecutionOutput::Inserted { record_id } => record_id,
            _ => panic!("expected inserted output"),
        };

        let delete_result = executor
            .execute(ExecutionPlan::DeleteById { record_id })
            .expect("failed to execute delete plan");

        assert_eq!(delete_result, ExecutionOutput::Deleted { affected_rows: 1 });

        let select_result = executor.execute(ExecutionPlan::SelectById { record_id });

        assert!(matches!(
            select_result,
            Err(crate::cli::executor::ExecutorError::Access(
                AccessError::PageNotFound { page_id: 0 }
            ))
        ));
    }

    #[test]
    fn execute_propagates_access_error() {
        let mut executor = AccessMethodExecutor::new(MockAccessMethod::new());

        let result = executor.execute(ExecutionPlan::SelectById {
            record_id: RecordId::new(999, 0),
        });

        assert!(matches!(
            result,
            Err(crate::cli::executor::ExecutorError::Access(
                AccessError::PageNotFound { page_id: 999 }
            ))
        ));
    }
}
