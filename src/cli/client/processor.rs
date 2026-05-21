use crate::cli::executor::{ExecutionOutput, Executor, ExecutorError};
use crate::cli::parser::{Parser, ParserError};
use crate::cli::planner::{Planner, PlannerError};

pub trait SqlProcessor {
    fn execute_sql(&mut self, sql: &str) -> Result<ExecutionOutput, ProcessError>;
}

pub struct PipelineSqlProcessor<P, L, E> {
    parser: P,
    planner: L,
    executor: E,
}

impl<P, L, E> PipelineSqlProcessor<P, L, E> {
    pub fn new(parser: P, planner: L, executor: E) -> Self {
        Self {
            parser,
            planner,
            executor,
        }
    }

    pub fn parser(&self) -> &P {
        &self.parser
    }

    pub fn planner(&self) -> &L {
        &self.planner
    }

    pub fn executor(&self) -> &E {
        &self.executor
    }
}

impl<P, L, E> SqlProcessor for PipelineSqlProcessor<P, L, E>
where
    P: Parser,
    L: Planner,
    E: Executor,
{
    fn execute_sql(&mut self, sql: &str) -> Result<ExecutionOutput, ProcessError> {
        let statement = self.parser.parse(sql).map_err(ProcessError::Parser)?;
        let plan = self
            .planner
            .plan(statement)
            .map_err(ProcessError::Planner)?;

        self.executor.execute(plan).map_err(ProcessError::Executor)
    }
}

#[derive(Debug)]
pub enum ProcessError {
    Parser(ParserError),
    Planner(PlannerError),
    Executor(ExecutorError),
}
