#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    CreateTable(CreateTableStatement),
    Insert(InsertStatement),
    InsertInto(InsertIntoStatement),
    Select(SelectStatement),
    SelectFrom(SelectFromStatement),
    Delete(DeleteStatement),
    DeleteFrom(DeleteFromStatement),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CreateTableStatement {
    pub table_name: String,
    pub columns: Vec<ColumnDefinitionAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnDefinitionAst {
    pub name: String,
    pub type_name: String,
    pub nullable: bool,
    pub default_literal: Option<LiteralAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LiteralAst {
    Number(u64),
    String(Vec<u8>),
    Boolean(bool),
    Null,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertStatement {
    pub record: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertIntoStatement {
    pub table_name: String,
    pub columns: Vec<String>,
    pub values: Vec<LiteralAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectStatement {
    pub filter: FilterExpression,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectFromStatement {
    pub table_name: String,
    pub projections: Vec<ProjectionAst>,
    pub predicate: Option<PredicateAst>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionAst {
    pub column_name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PredicateAst {
    pub column_name: String,
    pub literal: LiteralAst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteStatement {
    pub filter: FilterExpression,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteFromStatement {
    pub table_name: String,
    pub predicate: PredicateAst,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FilterExpression {
    RecordIdEquals(RecordIdLiteral),
    AlwaysTrue,
    AlwaysFalse,
    And(Vec<FilterExpression>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RecordIdLiteral {
    pub page_id: u64,
    pub slot_id: u64,
}

impl RecordIdLiteral {
    pub fn new(page_id: u64, slot_id: u64) -> Self {
        Self { page_id, slot_id }
    }
}
