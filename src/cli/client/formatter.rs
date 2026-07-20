use crate::access::AccessError;
use crate::catalog::{ColumnType, Value};
use crate::cli::executor::{ExecutionOutput, ExecutorError};
use crate::cli::parser::ParserError;
use crate::cli::planner::PlannerError;
use crate::page::PageError;

pub fn format_execution_output(output: &ExecutionOutput) -> String {
    match output {
        ExecutionOutput::CreatedTable { table_id } => {
            format!("OK: created table_id={}", table_id.value())
        }
        ExecutionOutput::Inserted { record_id } => {
            format!(
                "OK: inserted record_id=({}, {})",
                record_id.page_id(),
                record_id.slot_id()
            )
        }
        ExecutionOutput::Selected { record } => {
            format!("OK: selected record={}", format_record(record))
        }
        ExecutionOutput::SelectedRows { columns, rows } => format!(
            "OK: selected columns=[{}] rows=[{}]",
            columns
                .iter()
                .map(|column| column.name())
                .collect::<Vec<_>>()
                .join(", "),
            rows.iter()
                .map(|row| format!(
                    "[{}]",
                    row.iter().map(format_value).collect::<Vec<_>>().join(", ")
                ))
                .collect::<Vec<_>>()
                .join(", ")
        ),
        ExecutionOutput::Deleted { affected_rows } => {
            format!("OK: deleted affected_rows={affected_rows}")
        }
    }
}

pub fn format_parser_error(error: &ParserError) -> String {
    format!("Parse error: {error}")
}

pub fn format_planner_error(error: &PlannerError) -> String {
    match error {
        PlannerError::Binding { source } => {
            format!("Plan error: {source}")
        }
        PlannerError::ValueCountMismatch {
            table_name,
            column_names,
            expected,
            actual,
        } => format!(
            "Plan error: value count mismatch in table {table_name} for columns [{}]: expected={expected}, actual={actual}",
            column_names.join(", ")
        ),
        PlannerError::NotNullViolation {
            table_name,
            column_name,
        } => format!("Plan error: not-null violation in table {table_name}, column {column_name}"),
        PlannerError::TypeMismatch {
            table_name,
            column_name,
            expected,
            actual,
        } => format!(
            "Plan error: type mismatch in table {table_name}, column {column_name}: expected={}, actual={}",
            format_column_type(*expected),
            format_column_type(*actual)
        ),
        PlannerError::InvalidDefault {
            table_name,
            column_name,
            default_expression,
        } => format!(
            "Plan error: invalid default in table {table_name}, column {column_name}: {default_expression}"
        ),
        PlannerError::UnsupportedStatement { statement } => {
            format!("Plan error: unsupported statement: {statement}")
        }
        PlannerError::UnsupportedFilter { message } => {
            format!("Plan error: unsupported filter: {message}")
        }
        PlannerError::UnsatisfiableFilter { operation } => {
            format!("Plan error: unsatisfiable filter for {operation}")
        }
        PlannerError::InvalidRecordIdLiteral { page_id, slot_id } => {
            format!("Plan error: invalid record_id literal ({page_id}, {slot_id})")
        }
        PlannerError::UnsupportedColumnType {
            table_name,
            column_name,
            type_name,
        } => format!(
            "Plan error: unsupported column type in table {table_name}, column {column_name}: {type_name}"
        ),
        PlannerError::IntegerOutOfRange { value } => {
            format!("Plan error: integer literal is out of INT64 range: {value}")
        }
        PlannerError::InvalidTextLiteral => {
            "Plan error: text literal is not valid UTF-8".to_owned()
        }
        PlannerError::InvalidSchema { message } => {
            format!("Plan error: invalid schema: {message}")
        }
        PlannerError::InvalidPlan { message } => {
            format!("Plan error: invalid logical plan: {message}")
        }
    }
}

fn format_column_type(column_type: ColumnType) -> &'static str {
    match column_type {
        ColumnType::Int64 => "INT64",
        ColumnType::Bool => "BOOL",
        ColumnType::Text => "TEXT",
        ColumnType::Bytes => "BYTES",
    }
}

pub fn format_executor_error(error: &ExecutorError) -> String {
    match error {
        ExecutorError::Access(error) => {
            format!("Execution error: {}", format_access_error(error))
        }
        ExecutorError::DuplicateTableName { table_name } => {
            format!("Execution error: table already exists: {table_name}")
        }
        ExecutorError::RowCodec(error) => {
            format!("Execution error: row encoding failed: {error}")
        }
        ExecutorError::ColumnNotFound {
            table_id,
            column_id,
        } => format!(
            "Execution error: column not found: table_id={}, column_id={column_id}",
            table_id.value()
        ),
        ExecutorError::PredicateTypeMismatch {
            column_id,
            expected,
            actual,
        } => format!(
            "Execution error: predicate type mismatch for column_id={column_id}: expected={}, actual={}",
            format_column_type(*expected),
            format_column_type(*actual)
        ),
        ExecutorError::Catalog { message } => {
            format!("Execution error: catalog access failed: {message}")
        }
    }
}

fn format_record(record: &[u8]) -> String {
    match std::str::from_utf8(record) {
        Ok(value) => format!("'{value}'"),
        Err(_) => format!("{record:?}"),
    }
}

fn format_value(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_owned(),
        Value::Int64(value) => value.to_string(),
        Value::Bool(true) => "TRUE".to_owned(),
        Value::Bool(false) => "FALSE".to_owned(),
        Value::Text(value) => format!("'{}'", value.replace('\'', "''")),
        Value::Bytes(value) => {
            let hex = value
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect::<String>();
            format!("X'{hex}'")
        }
    }
}

fn format_access_error(error: &AccessError) -> String {
    match error {
        AccessError::Page(error) => format!("page error: {}", format_page_error(error)),
        AccessError::PageNotFound { page_id } => format!("page not found: page_id={page_id}"),
        AccessError::NoWritablePage => "no writable page".to_string(),
        AccessError::InvalidAccessPage { page_id, message } => {
            format!("invalid page access: page_id={page_id}, message={message}")
        }
        AccessError::TableNotFound { table_id } => {
            format!("table storage not found: table_id={}", table_id.value())
        }
        AccessError::DuplicateTableName { table_name } => {
            format!("table already exists: {table_name}")
        }
        AccessError::RecordNotInTable {
            table_id,
            record_id,
        } => format!(
            "record does not belong to table: table_id={}, page_id={}, slot_id={}",
            table_id.value(),
            record_id.page_id(),
            record_id.slot_id()
        ),
        AccessError::TableStorage { table_id, message } => format!(
            "table storage error: table_id={}, message={message}",
            table_id.value()
        ),
        AccessError::TableOperationUnsupported { operation } => {
            format!("table operation is unsupported: operation={operation}")
        }
    }
}

fn format_page_error(error: &PageError) -> String {
    match error {
        PageError::InvalidPageSize {
            expected_min,
            actual,
        } => {
            format!("invalid page size: expected_min={expected_min}, actual={actual}")
        }
        PageError::InvalidMagic { actual } => {
            format!("invalid page header magic: actual={actual}")
        }
        PageError::InvalidPageType { actual } => {
            format!("invalid page type: actual={actual}")
        }
        PageError::NotEnoughSpace {
            required,
            available,
        } => {
            format!("not enough space: required={required}, available={available}")
        }
        PageError::InvalidSlotId {
            slot_id,
            slot_count,
        } => {
            format!("invalid slot id: slot_id={slot_id}, slot_count={slot_count}")
        }
        PageError::DeletedSlot { slot_id } => {
            format!("deleted slot: slot_id={slot_id}")
        }
        PageError::CorruptedPage { message } => {
            format!("corrupted page: {message}")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ColumnSchema, TableId};
    use crate::cli::binder::BinderError;
    use crate::storage::RowCodecError;

    #[test]
    fn formats_created_table_output() {
        assert_eq!(
            format_execution_output(&ExecutionOutput::CreatedTable {
                table_id: TableId::new(42)
            }),
            "OK: created table_id=42"
        );
    }

    #[test]
    fn formats_selected_columns_and_typed_rows_in_projection_order() {
        let output = ExecutionOutput::SelectedRows {
            columns: vec![
                ColumnSchema::new(2, "name", ColumnType::Text, false, None),
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(3, "enabled", ColumnType::Bool, false, None),
                ColumnSchema::new(4, "payload", ColumnType::Bytes, true, None),
            ],
            rows: vec![
                vec![
                    Value::Text("O'Reilly".to_owned()),
                    Value::Int64(7),
                    Value::Bool(true),
                    Value::Bytes(vec![0, 15, 255]),
                ],
                vec![
                    Value::Text("anonymous".to_owned()),
                    Value::Int64(8),
                    Value::Bool(false),
                    Value::Null,
                ],
            ],
        };

        assert_eq!(
            format_execution_output(&output),
            "OK: selected columns=[name, id, enabled, payload] rows=[['O''Reilly', 7, TRUE, X'000fff'], ['anonymous', 8, FALSE, NULL]]"
        );
    }

    #[test]
    fn formats_an_empty_selected_result_deterministically() {
        let output = ExecutionOutput::SelectedRows {
            columns: vec![ColumnSchema::new(1, "id", ColumnType::Int64, false, None)],
            rows: vec![],
        };

        assert_eq!(
            format_execution_output(&output),
            "OK: selected columns=[id] rows=[]"
        );
    }

    #[test]
    fn formats_duplicate_table_name_error() {
        assert_eq!(
            format_executor_error(&ExecutorError::DuplicateTableName {
                table_name: "users".to_owned()
            }),
            "Execution error: table already exists: users"
        );
    }

    #[test]
    fn formats_row_encoding_error() {
        assert_eq!(
            format_executor_error(&ExecutorError::RowCodec(RowCodecError::NotNullViolation {
                column_index: 1,
                column_name: "name".to_owned(),
            })),
            "Execution error: row encoding failed: NULL is not allowed for column 1 (name)"
        );
    }

    #[test]
    fn formats_equality_filter_errors() {
        assert_eq!(
            format_executor_error(&ExecutorError::ColumnNotFound {
                table_id: TableId::new(10),
                column_id: 99,
            }),
            "Execution error: column not found: table_id=10, column_id=99"
        );
        assert_eq!(
            format_executor_error(&ExecutorError::PredicateTypeMismatch {
                column_id: 4,
                expected: ColumnType::Int64,
                actual: ColumnType::Bool,
            }),
            "Execution error: predicate type mismatch for column_id=4: expected=INT64, actual=BOOL"
        );
    }

    #[test]
    fn formats_binding_errors_as_planner_errors() {
        let error = PlannerError::Binding {
            source: BinderError::UnknownColumn {
                table_name: "accounts".to_owned(),
                column_name: "missing".to_owned(),
            },
        };

        assert_eq!(
            format_planner_error(&error),
            "Plan error: unknown column in table accounts: missing"
        );
    }

    #[test]
    fn formats_value_count_mismatch_with_table_and_columns() {
        let error = PlannerError::ValueCountMismatch {
            table_name: "accounts".to_owned(),
            column_names: vec!["id".to_owned(), "name".to_owned()],
            expected: 2,
            actual: 1,
        };

        assert_eq!(
            format_planner_error(&error),
            "Plan error: value count mismatch in table accounts for columns [id, name]: expected=2, actual=1"
        );
    }

    #[test]
    fn formats_not_null_violation_with_table_and_column() {
        let error = PlannerError::NotNullViolation {
            table_name: "accounts".to_owned(),
            column_name: "id".to_owned(),
        };

        assert_eq!(
            format_planner_error(&error),
            "Plan error: not-null violation in table accounts, column id"
        );
    }

    #[test]
    fn formats_type_mismatch_with_table_column_and_types() {
        let error = PlannerError::TypeMismatch {
            table_name: "accounts".to_owned(),
            column_name: "enabled".to_owned(),
            expected: ColumnType::Bool,
            actual: ColumnType::Text,
        };

        assert_eq!(
            format_planner_error(&error),
            "Plan error: type mismatch in table accounts, column enabled: expected=BOOL, actual=TEXT"
        );
    }

    #[test]
    fn formats_invalid_default_with_table_and_column() {
        let error = PlannerError::InvalidDefault {
            table_name: "accounts".to_owned(),
            column_name: "enabled".to_owned(),
            default_expression: "NOT A LITERAL".to_owned(),
        };

        assert_eq!(
            format_planner_error(&error),
            "Plan error: invalid default in table accounts, column enabled: NOT A LITERAL"
        );
    }
}
