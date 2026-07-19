use crate::cli::optimizer::Optimizer;
use crate::cli::planner::{FilterExpression, LogicalPlan};

#[derive(Debug, Clone, Copy, Default)]
pub struct RuleBasedOptimizer;

impl Optimizer for RuleBasedOptimizer {
    fn optimize(&self, plan: LogicalPlan) -> LogicalPlan {
        match plan {
            LogicalPlan::CreateTable {
                table_name,
                columns,
            } => LogicalPlan::CreateTable {
                table_name,
                columns,
            },
            LogicalPlan::Insert { record } => LogicalPlan::Insert { record },
            LogicalPlan::InsertRow { table_id, values } => {
                LogicalPlan::InsertRow { table_id, values }
            }
            LogicalPlan::Select { filter } => LogicalPlan::Select {
                filter: normalize_filter(filter),
            },
            LogicalPlan::SeqScan { table_id } => LogicalPlan::SeqScan { table_id },
            LogicalPlan::Filter { input, predicate } => LogicalPlan::Filter {
                input: Box::new(self.optimize(*input)),
                predicate,
            },
            LogicalPlan::Projection { input, expressions } => LogicalPlan::Projection {
                input: Box::new(self.optimize(*input)),
                expressions,
            },
            LogicalPlan::Delete { filter } => LogicalPlan::Delete {
                filter: normalize_filter(filter),
            },
            LogicalPlan::DeleteByFilter {
                table_id,
                predicate,
            } => LogicalPlan::DeleteByFilter {
                table_id,
                predicate,
            },
        }
    }
}

fn normalize_filter(filter: FilterExpression) -> FilterExpression {
    match filter {
        FilterExpression::And(conditions) => normalize_and(conditions),
        other => other,
    }
}

fn normalize_and(conditions: Vec<FilterExpression>) -> FilterExpression {
    let mut normalized_conditions = Vec::new();

    for condition in conditions {
        let normalized = normalize_filter(condition);

        match normalized {
            FilterExpression::AlwaysFalse => return FilterExpression::AlwaysFalse,
            FilterExpression::AlwaysTrue => {}
            FilterExpression::And(nested) => {
                for nested_condition in nested {
                    if nested_condition == FilterExpression::AlwaysFalse {
                        return FilterExpression::AlwaysFalse;
                    }

                    if nested_condition != FilterExpression::AlwaysTrue
                        && !normalized_conditions.contains(&nested_condition)
                    {
                        normalized_conditions.push(nested_condition);
                    }
                }
            }
            other => {
                if !normalized_conditions.contains(&other) {
                    normalized_conditions.push(other);
                }
            }
        }
    }

    match normalized_conditions.len() {
        0 => FilterExpression::AlwaysTrue,
        1 => normalized_conditions.remove(0),
        _ => FilterExpression::And(normalized_conditions),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli::planner::RecordIdLiteral;

    #[test]
    fn normalize_and_flattens_nested_conditions() {
        let optimizer = RuleBasedOptimizer;
        let plan = LogicalPlan::Select {
            filter: FilterExpression::And(vec![
                FilterExpression::AlwaysTrue,
                FilterExpression::And(vec![
                    FilterExpression::RecordIdEquals(RecordIdLiteral::new(1, 2)),
                    FilterExpression::AlwaysTrue,
                ]),
            ]),
        };

        let optimized = optimizer.optimize(plan);

        assert_eq!(
            optimized,
            LogicalPlan::Select {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(1, 2)),
            }
        );
    }

    #[test]
    fn normalize_and_deduplicates_conditions() {
        let optimizer = RuleBasedOptimizer;
        let record_id = FilterExpression::RecordIdEquals(RecordIdLiteral::new(4, 5));
        let plan = LogicalPlan::Delete {
            filter: FilterExpression::And(vec![record_id.clone(), record_id]),
        };

        let optimized = optimizer.optimize(plan);

        assert_eq!(
            optimized,
            LogicalPlan::Delete {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(4, 5)),
            }
        );
    }

    #[test]
    fn normalize_and_short_circuits_on_always_false() {
        let optimizer = RuleBasedOptimizer;
        let plan = LogicalPlan::Delete {
            filter: FilterExpression::And(vec![
                FilterExpression::RecordIdEquals(RecordIdLiteral::new(4, 5)),
                FilterExpression::AlwaysFalse,
            ]),
        };

        let optimized = optimizer.optimize(plan);

        assert_eq!(
            optimized,
            LogicalPlan::Delete {
                filter: FilterExpression::AlwaysFalse
            }
        );
    }
}
