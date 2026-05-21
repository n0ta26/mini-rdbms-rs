use crate::cli::planner::FilterExpression;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogicalPlan {
    Insert { record: Vec<u8> },
    Select { filter: FilterExpression },
    Delete { filter: FilterExpression },
}
