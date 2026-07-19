use crate::catalog::{ColumnType, TableId};
use crate::cli::binder::BoundColumnRef;
use crate::cli::parser::{ColumnDefinitionAst, LiteralAst};
use crate::cli::planner::FilterExpression;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicalPlan {
    CreateTable {
        table_name: String,
        columns: Vec<ColumnDefinitionAst>,
    },
    Insert {
        record: Vec<u8>,
    },
    InsertRow {
        table_id: TableId,
        values: Vec<InsertValue>,
    },
    Select {
        filter: FilterExpression,
    },
    SeqScan {
        table_id: TableId,
    },
    Filter {
        input: Box<LogicalPlan>,
        predicate: LogicalExpression,
    },
    Projection {
        input: Box<LogicalPlan>,
        expressions: Vec<LogicalExpression>,
    },
    Delete {
        filter: FilterExpression,
    },
    DeleteByFilter {
        table_id: TableId,
        predicate: LogicalExpression,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertValue {
    pub column: BoundColumnRef,
    pub value: LogicalExpression,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicalExpression {
    Column(BoundColumnRef),
    Literal {
        value: LiteralAst,
        data_type: ColumnType,
    },
    Equals {
        left: Box<LogicalExpression>,
        right: Box<LogicalExpression>,
    },
}

impl LogicalExpression {
    pub const fn data_type(&self) -> ColumnType {
        match self {
            Self::Column(column) => column.data_type,
            Self::Literal { data_type, .. } => *data_type,
            Self::Equals { .. } => ColumnType::Bool,
        }
    }

    pub fn nullable(&self) -> bool {
        match self {
            Self::Column(column) => column.nullable,
            Self::Literal { value, .. } => value == &LiteralAst::Null,
            Self::Equals { left, right } => left.nullable() || right.nullable(),
        }
    }
}
