#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Statement {
    Insert(InsertStatement),
    Select(SelectStatement),
    Delete(DeleteStatement),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InsertStatement {
    pub record: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectStatement {
    pub filter: FilterExpression,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeleteStatement {
    pub filter: FilterExpression,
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
