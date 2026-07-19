use crate::access::RecordId;
use crate::cli::executor::ExecutionPlan;
use crate::cli::optimizer::{Optimizer, RuleBasedOptimizer};
use crate::cli::planner::{
    DeleteStatement, FilterExpression, InsertStatement, LogicalPlan, Planner, PlannerError,
    PlannerResult, RecordIdLiteral, SelectStatement, Statement,
};
use crate::page::SlotId;

#[derive(Debug, Clone, Default)]
pub struct QueryPlanner<O = RuleBasedOptimizer> {
    optimizer: O,
}

impl<O> QueryPlanner<O> {
    pub fn new(optimizer: O) -> Self {
        Self { optimizer }
    }
}

impl<O> Planner for QueryPlanner<O>
where
    O: Optimizer,
{
    fn plan(&self, statement: Statement) -> PlannerResult<ExecutionPlan> {
        let logical_plan = match statement {
            Statement::CreateTable(_) => {
                return Err(PlannerError::UnsupportedStatement {
                    statement: "CREATE TABLE",
                });
            }
            Statement::Insert(statement) => self.plan_insert(statement),
            Statement::InsertInto(_) => {
                return Err(PlannerError::UnsupportedStatement {
                    statement: "INSERT INTO",
                });
            }
            Statement::Select(statement) => self.plan_select(statement),
            Statement::SelectFrom(_) => {
                return Err(PlannerError::UnsupportedStatement {
                    statement: "SELECT FROM",
                });
            }
            Statement::Delete(statement) => self.plan_delete(statement),
            Statement::DeleteFrom(_) => {
                return Err(PlannerError::UnsupportedStatement {
                    statement: "DELETE FROM",
                });
            }
        };

        let optimized_plan = self.optimizer.optimize(logical_plan);
        self.lower_logical_plan(optimized_plan)
    }
}

impl<O> QueryPlanner<O>
where
    O: Optimizer,
{
    fn plan_insert(&self, statement: InsertStatement) -> LogicalPlan {
        LogicalPlan::Insert {
            record: statement.record,
        }
    }

    fn plan_select(&self, statement: SelectStatement) -> LogicalPlan {
        LogicalPlan::Select {
            filter: statement.filter,
        }
    }

    fn plan_delete(&self, statement: DeleteStatement) -> LogicalPlan {
        LogicalPlan::Delete {
            filter: statement.filter,
        }
    }

    fn lower_logical_plan(&self, logical_plan: LogicalPlan) -> PlannerResult<ExecutionPlan> {
        match logical_plan {
            LogicalPlan::CreateTable { .. }
            | LogicalPlan::InsertRow { .. }
            | LogicalPlan::SeqScan { .. }
            | LogicalPlan::Filter { .. }
            | LogicalPlan::Projection { .. }
            | LogicalPlan::DeleteByFilter { .. } => Err(PlannerError::UnsupportedStatement {
                statement: "table-oriented logical plan",
            }),
            LogicalPlan::Insert { record } => Ok(ExecutionPlan::Insert { record }),
            LogicalPlan::Select { filter } => self.lower_select(filter),
            LogicalPlan::Delete { filter } => self.lower_delete(filter),
        }
    }

    fn lower_select(&self, filter: FilterExpression) -> PlannerResult<ExecutionPlan> {
        match filter {
            FilterExpression::RecordIdEquals(record_id) => {
                let record_id = to_record_id(record_id)?;
                Ok(ExecutionPlan::SelectById { record_id })
            }
            FilterExpression::AlwaysFalse => Err(PlannerError::UnsatisfiableFilter {
                operation: "SELECT",
            }),
            other => Err(PlannerError::UnsupportedFilter {
                message: format!(
                    "SELECT currently supports only RecordIdEquals filter, got {other:?}"
                ),
            }),
        }
    }

    fn lower_delete(&self, filter: FilterExpression) -> PlannerResult<ExecutionPlan> {
        match filter {
            FilterExpression::RecordIdEquals(record_id) => {
                let record_id = to_record_id(record_id)?;
                Ok(ExecutionPlan::DeleteById { record_id })
            }
            FilterExpression::AlwaysFalse => Err(PlannerError::UnsatisfiableFilter {
                operation: "DELETE",
            }),
            other => Err(PlannerError::UnsupportedFilter {
                message: format!(
                    "DELETE currently supports only RecordIdEquals filter, got {other:?}"
                ),
            }),
        }
    }
}

fn to_record_id(record_id: RecordIdLiteral) -> PlannerResult<RecordId> {
    let slot_id: SlotId =
        record_id
            .slot_id
            .try_into()
            .map_err(|_| PlannerError::InvalidRecordIdLiteral {
                page_id: record_id.page_id,
                slot_id: record_id.slot_id,
            })?;

    Ok(RecordId::new(record_id.page_id, slot_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::parser::{
        CreateTableStatement, DeleteFromStatement, InsertIntoStatement, LiteralAst, PredicateAst,
        ProjectionAst, SelectFromStatement,
    };

    #[test]
    fn plan_returns_error_for_create_table_statement() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::CreateTable(CreateTableStatement {
            table_name: "users".to_string(),
            columns: vec![],
        }));

        assert_eq!(
            result,
            Err(PlannerError::UnsupportedStatement {
                statement: "CREATE TABLE",
            })
        );
    }

    #[test]
    fn plan_insert_statement() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let plan = planner
            .plan(Statement::Insert(InsertStatement {
                record: b"hello".to_vec(),
            }))
            .expect("failed to plan insert");

        assert_eq!(
            plan,
            ExecutionPlan::Insert {
                record: b"hello".to_vec(),
            }
        );
    }

    #[test]
    fn plan_returns_error_for_insert_into_statement() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::InsertInto(InsertIntoStatement {
            table_name: "users".to_string(),
            columns: vec!["id".to_string()],
            values: vec![LiteralAst::Number(1)],
        }));

        assert_eq!(
            result,
            Err(PlannerError::UnsupportedStatement {
                statement: "INSERT INTO",
            })
        );
    }

    #[test]
    fn plan_select_statement_by_record_id() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let plan = planner
            .plan(Statement::Select(SelectStatement {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(3, 9)),
            }))
            .expect("failed to plan select");

        assert_eq!(
            plan,
            ExecutionPlan::SelectById {
                record_id: RecordId::new(3, 9)
            }
        );
    }

    #[test]
    fn plan_returns_error_for_select_from_statement() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::SelectFrom(SelectFromStatement {
            table_name: "users".to_string(),
            projections: vec![ProjectionAst {
                column_name: "id".to_string(),
            }],
            predicate: Some(PredicateAst {
                column_name: "id".to_string(),
                literal: LiteralAst::Number(1),
            }),
        }));

        assert_eq!(
            result,
            Err(PlannerError::UnsupportedStatement {
                statement: "SELECT FROM",
            })
        );
    }

    #[test]
    fn plan_delete_statement_by_record_id() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let plan = planner
            .plan(Statement::Delete(DeleteStatement {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(8, 1)),
            }))
            .expect("failed to plan delete");

        assert_eq!(
            plan,
            ExecutionPlan::DeleteById {
                record_id: RecordId::new(8, 1)
            }
        );
    }

    #[test]
    fn plan_returns_error_for_delete_from_statement() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::DeleteFrom(DeleteFromStatement {
            table_name: "users".to_string(),
            predicate: PredicateAst {
                column_name: "id".to_string(),
                literal: LiteralAst::Number(1),
            },
        }));

        assert_eq!(
            result,
            Err(PlannerError::UnsupportedStatement {
                statement: "DELETE FROM",
            })
        );
    }

    #[test]
    fn plan_select_normalizes_and_condition() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let plan = planner
            .plan(Statement::Select(SelectStatement {
                filter: FilterExpression::And(vec![
                    FilterExpression::AlwaysTrue,
                    FilterExpression::RecordIdEquals(RecordIdLiteral::new(4, 2)),
                ]),
            }))
            .expect("failed to plan normalized select");

        assert_eq!(
            plan,
            ExecutionPlan::SelectById {
                record_id: RecordId::new(4, 2)
            }
        );
    }

    #[test]
    fn plan_delete_rejects_unsatisfiable_filter() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::Delete(DeleteStatement {
            filter: FilterExpression::And(vec![
                FilterExpression::RecordIdEquals(RecordIdLiteral::new(4, 2)),
                FilterExpression::AlwaysFalse,
            ]),
        }));

        assert_eq!(
            result,
            Err(PlannerError::UnsatisfiableFilter {
                operation: "DELETE"
            })
        );
    }

    #[test]
    fn plan_returns_error_for_unbounded_select() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::Select(SelectStatement {
            filter: FilterExpression::AlwaysTrue,
        }));

        assert!(matches!(
            result,
            Err(PlannerError::UnsupportedFilter { .. })
        ));
    }

    #[test]
    fn plan_returns_error_for_invalid_slot_id() {
        let planner = QueryPlanner::new(RuleBasedOptimizer);

        let result = planner.plan(Statement::Select(SelectStatement {
            filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(
                1,
                u64::from(u16::MAX) + 1,
            )),
        }));

        assert!(matches!(
            result,
            Err(PlannerError::InvalidRecordIdLiteral {
                page_id: 1,
                slot_id
            }) if slot_id == u64::from(u16::MAX) + 1
        ));
    }
}
