use crate::catalog::{ColumnSchema, TableId};
use crate::cli::executor::{
    ExecutionOutput, ExecutionRow, ExecutorError, ExecutorResult, RowOperator,
};

/// Selects decoded columns in the exact order requested by a query.
pub struct Projection<I> {
    input: I,
    column_indices: Vec<usize>,
    columns: Vec<ColumnSchema>,
}

impl<I> Projection<I>
where
    I: RowOperator,
{
    pub fn new(input: I, column_ids: impl IntoIterator<Item = u64>) -> ExecutorResult<Self> {
        let table_id = input.table_id();
        let mut column_indices = Vec::new();
        let mut columns = Vec::new();

        for column_id in column_ids {
            let Some((column_index, column)) = input
                .columns()
                .iter()
                .enumerate()
                .find(|(_, column)| column.column_id() == column_id)
            else {
                return Err(ExecutorError::ColumnNotFound {
                    table_id,
                    column_id,
                });
            };

            column_indices.push(column_index);
            columns.push(column.clone());
        }

        Ok(Self {
            input,
            column_indices,
            columns,
        })
    }

    /// Materializes the projected values as a multi-row SELECT result.
    pub fn execute(mut self) -> ExecutorResult<ExecutionOutput> {
        let rows = self
            .by_ref()
            .map(|result| result.map(|row| row.into_parts().1))
            .collect::<ExecutorResult<Vec<_>>>()?;

        Ok(ExecutionOutput::SelectedRows {
            columns: self.columns,
            rows,
        })
    }
}

impl<I> Iterator for Projection<I>
where
    I: RowOperator,
{
    type Item = ExecutorResult<ExecutionRow>;

    fn next(&mut self) -> Option<Self::Item> {
        self.input.next().map(|result| {
            let row = result?;
            let (record_id, values) = row.into_parts();
            let projected_values = self
                .column_indices
                .iter()
                .map(|column_index| values[*column_index].clone())
                .collect();

            Ok(ExecutionRow::new(record_id, projected_values))
        })
    }
}

impl<I> RowOperator for Projection<I>
where
    I: RowOperator,
{
    fn table_id(&self) -> TableId {
        self.input.table_id()
    }

    fn columns(&self) -> &[ColumnSchema] {
        &self.columns
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{AccessError, RecordId};
    use crate::catalog::{ColumnType, TableSchema, Value};

    struct TestRows {
        schema: TableSchema,
        rows: std::vec::IntoIter<ExecutorResult<ExecutionRow>>,
    }

    impl Iterator for TestRows {
        type Item = ExecutorResult<ExecutionRow>;

        fn next(&mut self) -> Option<Self::Item> {
            self.rows.next()
        }
    }

    impl RowOperator for TestRows {
        fn table_id(&self) -> TableId {
            self.schema.table_id()
        }

        fn columns(&self) -> &[ColumnSchema] {
            self.schema.columns()
        }
    }

    fn schema() -> TableSchema {
        TableSchema::new(
            10,
            "users",
            vec![
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(4, "name", ColumnType::Text, false, None),
                ColumnSchema::new(9, "active", ColumnType::Bool, false, None),
            ],
        )
        .expect("schema should be valid")
    }

    fn rows(values: Vec<ExecutorResult<ExecutionRow>>) -> TestRows {
        TestRows {
            schema: schema(),
            rows: values.into_iter(),
        }
    }

    #[test]
    fn projects_values_and_metadata_in_requested_column_order() {
        let input = rows(vec![Ok(ExecutionRow::new(
            RecordId::new(3, 2),
            vec![
                Value::Int64(7),
                Value::Text("Alice".to_owned()),
                Value::Bool(true),
            ],
        ))]);
        let mut projection = Projection::new(input, [9, 1]).expect("failed to build projection");

        assert_eq!(
            projection
                .columns()
                .iter()
                .map(ColumnSchema::column_id)
                .collect::<Vec<_>>(),
            vec![9, 1]
        );
        assert_eq!(
            projection
                .next()
                .expect("projection should produce one row")
                .expect("projection should succeed"),
            ExecutionRow::new(
                RecordId::new(3, 2),
                vec![Value::Bool(true), Value::Int64(7)],
            )
        );
    }

    #[test]
    fn preserves_duplicate_projection_columns() {
        let input = rows(vec![Ok(ExecutionRow::new(
            RecordId::new(1, 0),
            vec![
                Value::Int64(7),
                Value::Text("Alice".to_owned()),
                Value::Bool(true),
            ],
        ))]);

        let output = Projection::new(input, [4, 4])
            .expect("failed to build projection")
            .execute()
            .expect("failed to execute projection");

        let ExecutionOutput::SelectedRows { columns, rows } = output else {
            panic!("expected selected rows output");
        };
        assert_eq!(
            columns
                .iter()
                .map(ColumnSchema::column_id)
                .collect::<Vec<_>>(),
            vec![4, 4]
        );
        assert_eq!(
            rows,
            vec![vec![
                Value::Text("Alice".to_owned()),
                Value::Text("Alice".to_owned()),
            ]]
        );
    }

    #[test]
    fn rejects_unknown_columns() {
        let result = Projection::new(rows(vec![]), [99]);

        assert!(matches!(
            result,
            Err(ExecutorError::ColumnNotFound {
                table_id,
                column_id: 99,
            }) if table_id == TableId::new(10)
        ));
    }

    #[test]
    fn propagates_input_errors() {
        let input_error = ExecutorError::Access(AccessError::PageNotFound { page_id: 77 });
        let result = Projection::new(rows(vec![Err(input_error.clone())]), [1])
            .expect("failed to build projection")
            .execute();

        assert_eq!(result, Err(input_error));
    }
}
