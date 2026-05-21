use crate::cli::planner::LogicalPlan;

pub trait Optimizer {
    fn optimize(&self, plan: LogicalPlan) -> LogicalPlan;
}
