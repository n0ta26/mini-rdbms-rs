use crate::catalog::ColumnType;
use crate::cli::binder::BinderError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlannerError {
    Binding {
        source: BinderError,
    },
    ValueCountMismatch {
        table_name: String,
        column_names: Vec<String>,
        expected: usize,
        actual: usize,
    },
    NotNullViolation {
        table_name: String,
        column_name: String,
    },
    TypeMismatch {
        table_name: String,
        column_name: String,
        expected: ColumnType,
        actual: ColumnType,
    },
    InvalidDefault {
        table_name: String,
        column_name: String,
        default_expression: String,
    },
    UnsupportedStatement {
        statement: &'static str,
    },
    UnsupportedFilter {
        message: String,
    },
    UnsatisfiableFilter {
        operation: &'static str,
    },
    InvalidRecordIdLiteral {
        page_id: u64,
        slot_id: u64,
    },
    UnsupportedColumnType {
        table_name: String,
        column_name: String,
        type_name: String,
    },
    IntegerOutOfRange {
        value: u64,
    },
    InvalidTextLiteral,
    InvalidSchema {
        message: String,
    },
    InvalidPlan {
        message: String,
    },
}

impl From<BinderError> for PlannerError {
    fn from(source: BinderError) -> Self {
        Self::Binding { source }
    }
}

pub type PlannerResult<T> = Result<T, PlannerError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_binder_error_to_planner_error() {
        let source = BinderError::UnknownTable {
            table_name: "missing".to_owned(),
        };

        assert_eq!(
            PlannerError::from(source.clone()),
            PlannerError::Binding { source }
        );
    }
}
