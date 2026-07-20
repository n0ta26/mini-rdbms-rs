use crate::catalog::{ColumnSchema, TableId, Value};
use crate::cli::executor::{ExecutionRow, ExecutorError, ExecutorResult, RowOperator};

/// Keeps rows whose selected column equals a typed literal.
pub struct FilterEq<I> {
    input: I,
    column_index: usize,
    literal: Value,
}

impl<I> FilterEq<I>
where
    I: RowOperator,
{
    pub fn new(input: I, column_id: u64, literal: Value) -> ExecutorResult<Self> {
        let table_id = input.table_id();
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

        if let Some(actual) = literal.column_type()
            && actual != column.data_type()
        {
            return Err(ExecutorError::PredicateTypeMismatch {
                column_id,
                expected: column.data_type(),
                actual,
            });
        }

        Ok(Self {
            input,
            column_index,
            literal,
        })
    }
}

impl<I> Iterator for FilterEq<I>
where
    I: RowOperator,
{
    type Item = ExecutorResult<ExecutionRow>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            let row = match self.input.next()? {
                Ok(row) => row,
                Err(error) => return Some(Err(error)),
            };

            if values_equal(&row.values()[self.column_index], &self.literal) {
                return Some(Ok(row));
            }
        }
    }
}

impl<I> RowOperator for FilterEq<I>
where
    I: RowOperator,
{
    fn table_id(&self) -> TableId {
        self.input.table_id()
    }

    fn columns(&self) -> &[ColumnSchema] {
        self.input.columns()
    }
}

fn values_equal(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Null, Value::Null) => true,
        (Value::Null, _) | (_, Value::Null) => false,
        _ => left == right,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::{AccessError, RecordId};
    use crate::catalog::{ColumnType, TableSchema};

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
                ColumnSchema::new(4, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(9, "name", ColumnType::Text, true, None),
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
    fn keeps_only_rows_with_an_equal_value_in_column_id_order() {
        let input = rows(vec![
            Ok(ExecutionRow::new(
                RecordId::new(1, 0),
                vec![Value::Int64(1), Value::Text("Alice".to_owned())],
            )),
            Ok(ExecutionRow::new(
                RecordId::new(1, 1),
                vec![Value::Int64(2), Value::Text("Bob".to_owned())],
            )),
            Ok(ExecutionRow::new(
                RecordId::new(2, 0),
                vec![Value::Int64(3), Value::Text("Alice".to_owned())],
            )),
        ]);

        let result = FilterEq::new(input, 9, Value::Text("Alice".to_owned()))
            .expect("failed to build equality filter")
            .collect::<ExecutorResult<Vec<_>>>()
            .expect("failed to filter rows");

        assert_eq!(
            result
                .iter()
                .map(ExecutionRow::record_id)
                .collect::<Vec<_>>(),
            vec![RecordId::new(1, 0), RecordId::new(2, 0)]
        );
    }

    #[test]
    fn null_matches_null_but_not_non_null_values() {
        let null_row = ExecutionRow::new(RecordId::new(1, 0), vec![Value::Int64(1), Value::Null]);
        let text_row = ExecutionRow::new(
            RecordId::new(1, 1),
            vec![Value::Int64(2), Value::Text("Alice".to_owned())],
        );

        let null_matches = FilterEq::new(
            rows(vec![Ok(null_row.clone()), Ok(text_row.clone())]),
            9,
            Value::Null,
        )
        .expect("failed to build NULL equality filter")
        .collect::<ExecutorResult<Vec<_>>>()
        .expect("failed to filter NULL rows");
        let text_matches = FilterEq::new(
            rows(vec![Ok(null_row), Ok(text_row.clone())]),
            9,
            Value::Text("Alice".to_owned()),
        )
        .expect("failed to build text equality filter")
        .collect::<ExecutorResult<Vec<_>>>()
        .expect("failed to filter text rows");

        assert_eq!(null_matches[0].record_id(), RecordId::new(1, 0));
        assert_eq!(text_matches, vec![text_row]);
    }

    #[test]
    fn rejects_unknown_columns_and_literal_type_mismatches() {
        let missing = FilterEq::new(rows(vec![]), 99, Value::Int64(1));
        assert!(matches!(
            missing,
            Err(ExecutorError::ColumnNotFound {
                table_id,
                column_id: 99,
            }) if table_id == TableId::new(10)
        ));

        let mismatched = FilterEq::new(rows(vec![]), 4, Value::Bool(true));
        assert!(matches!(
            mismatched,
            Err(ExecutorError::PredicateTypeMismatch {
                column_id: 4,
                expected: ColumnType::Int64,
                actual: ColumnType::Bool,
            })
        ));
    }

    #[test]
    fn propagates_input_errors_without_evaluating_them() {
        let input_error = ExecutorError::Access(AccessError::PageNotFound { page_id: 77 });
        let result = FilterEq::new(rows(vec![Err(input_error.clone())]), 4, Value::Int64(1))
            .expect("failed to build equality filter")
            .next()
            .expect("filter should return the input error");

        assert_eq!(result, Err(input_error));
    }
}
