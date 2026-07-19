use crate::catalog::{ColumnType, TableId, TableSchema};
use crate::cli::parser::{
    CreateTableStatement, DeleteStatement, InsertStatement, LiteralAst, SelectStatement,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundStatement {
    CreateTable(CreateTableStatement),
    Insert(InsertStatement),
    InsertInto(BoundInsertIntoStatement),
    Select(SelectStatement),
    SelectFrom(BoundSelectFromStatement),
    Delete(DeleteStatement),
    DeleteFrom(BoundDeleteFromStatement),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundTableRef {
    pub table_id: TableId,
    pub schema: TableSchema,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundColumnRef {
    pub table_id: TableId,
    pub column_id: u64,
    pub data_type: ColumnType,
    pub nullable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundInsertIntoStatement {
    pub table: BoundTableRef,
    pub columns: Vec<BoundColumnRef>,
    pub values: Vec<LiteralAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundSelectFromStatement {
    pub table: BoundTableRef,
    pub projections: Vec<BoundColumnRef>,
    pub predicate: Option<BoundPredicate>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundPredicate {
    pub column: BoundColumnRef,
    pub literal: LiteralAst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundDeleteFromStatement {
    pub table: BoundTableRef,
    pub predicate: BoundPredicate,
}
