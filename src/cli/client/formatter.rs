use crate::access::AccessError;
use crate::cli::executor::{ExecutionOutput, ExecutorError};
use crate::cli::parser::ParserError;
use crate::cli::planner::PlannerError;
use crate::page::PageError;

pub fn format_execution_output(output: &ExecutionOutput) -> String {
    match output {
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
    }
}

pub fn format_executor_error(error: &ExecutorError) -> String {
    match error {
        ExecutorError::Access(error) => {
            format!("Execution error: {}", format_access_error(error))
        }
    }
}

fn format_record(record: &[u8]) -> String {
    match std::str::from_utf8(record) {
        Ok(value) => format!("'{value}'"),
        Err(_) => format!("{record:?}"),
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
    use crate::cli::binder::BinderError;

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
}
