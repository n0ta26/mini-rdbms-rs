use crate::cli::binder::{
    BoundDeleteFromStatement, BoundInsertIntoStatement, BoundPredicate, BoundSelectFromStatement,
    BoundStatement,
};
use crate::cli::planner::{
    InsertValue, LogicalExpression, LogicalPlan, PlannerError, PlannerResult,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct LogicalPlanner;

impl LogicalPlanner {
    pub const fn new() -> Self {
        Self
    }

    pub fn plan(&self, statement: BoundStatement) -> PlannerResult<LogicalPlan> {
        match statement {
            BoundStatement::CreateTable(statement) => Ok(LogicalPlan::CreateTable {
                table_name: statement.table_name,
                columns: statement.columns,
            }),
            BoundStatement::InsertInto(statement) => self.plan_insert_row(statement),
            BoundStatement::SelectFrom(statement) => Ok(self.plan_select_from(statement)),
            BoundStatement::DeleteFrom(statement) => Ok(self.plan_delete_from(statement)),
            BoundStatement::Insert(_) => Err(PlannerError::UnsupportedStatement {
                statement: "INSERT VALUES",
            }),
            BoundStatement::Select(_) => Err(PlannerError::UnsupportedStatement {
                statement: "SELECT WHERE RECORD_ID",
            }),
            BoundStatement::Delete(_) => Err(PlannerError::UnsupportedStatement {
                statement: "DELETE WHERE RECORD_ID",
            }),
        }
    }

    fn plan_insert_row(&self, statement: BoundInsertIntoStatement) -> PlannerResult<LogicalPlan> {
        let BoundInsertIntoStatement {
            table,
            columns,
            values,
        } = statement;

        if columns.len() != values.len() {
            return Err(PlannerError::ValueCountMismatch {
                table_name: table.schema.table_name().to_owned(),
                column_names: columns
                    .iter()
                    .map(|column| {
                        table
                            .schema
                            .column_by_id(column.column_id)
                            .expect("bound column must belong to the bound table")
                            .name()
                            .to_owned()
                    })
                    .collect(),
                expected: columns.len(),
                actual: values.len(),
            });
        }

        let values = columns
            .into_iter()
            .zip(values)
            .map(|(column, value)| InsertValue {
                value: LogicalExpression::Literal {
                    value,
                    data_type: column.data_type,
                },
                column,
            })
            .collect();

        Ok(LogicalPlan::InsertRow {
            table_id: table.table_id,
            values,
        })
    }

    fn plan_select_from(&self, statement: BoundSelectFromStatement) -> LogicalPlan {
        let BoundSelectFromStatement {
            table,
            projections,
            predicate,
        } = statement;
        let mut input = LogicalPlan::SeqScan {
            table_id: table.table_id,
        };

        if let Some(predicate) = predicate {
            input = LogicalPlan::Filter {
                input: Box::new(input),
                predicate: predicate_expression(predicate),
            };
        }

        LogicalPlan::Projection {
            input: Box::new(input),
            expressions: projections
                .into_iter()
                .map(LogicalExpression::Column)
                .collect(),
        }
    }

    fn plan_delete_from(&self, statement: BoundDeleteFromStatement) -> LogicalPlan {
        LogicalPlan::DeleteByFilter {
            table_id: statement.table.table_id,
            predicate: predicate_expression(statement.predicate),
        }
    }
}

fn predicate_expression(predicate: BoundPredicate) -> LogicalExpression {
    let data_type = predicate.column.data_type;

    LogicalExpression::Equals {
        left: Box::new(LogicalExpression::Column(predicate.column)),
        right: Box::new(LogicalExpression::Literal {
            value: predicate.literal,
            data_type,
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ColumnSchema, ColumnType, TableSchema};
    use crate::cli::binder::{BoundColumnRef, BoundTableRef};

    #[test]
    fn rejects_insert_rows_with_mismatched_values() {
        let schema = TableSchema::new(
            10,
            "accounts",
            vec![ColumnSchema::new(1, "id", ColumnType::Int64, false, None)],
        )
        .unwrap();
        let statement = BoundStatement::InsertInto(BoundInsertIntoStatement {
            table: BoundTableRef {
                table_id: schema.table_id(),
                schema,
            },
            columns: vec![BoundColumnRef {
                table_id: 10.into(),
                column_id: 1,
                data_type: ColumnType::Int64,
                nullable: false,
            }],
            values: vec![],
        });

        let result = LogicalPlanner::new().plan(statement);

        assert_eq!(
            result,
            Err(PlannerError::ValueCountMismatch {
                table_name: "accounts".to_owned(),
                column_names: vec!["id".to_owned()],
                expected: 1,
                actual: 0,
            })
        );
    }
}
