use crate::cli::executor::ExecutionPlan;
use crate::cli::planner::{PlannerResult, Statement};

pub trait Planner {
    fn plan(&self, statement: Statement) -> PlannerResult<ExecutionPlan>;
}
