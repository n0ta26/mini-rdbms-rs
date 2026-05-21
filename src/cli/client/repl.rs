use std::io::{self, BufRead, BufReader, Read, Write};

use crate::cli::client::ClientResult;
use crate::cli::client::formatter::{
    format_execution_output, format_executor_error, format_parser_error, format_planner_error,
};
use crate::cli::executor::{ExecutionOutput, Executor, ExecutorError};
use crate::cli::parser::{Parser, ParserError};
use crate::cli::planner::{Planner, PlannerError};

const DEFAULT_PROMPT: &str = "mini-rdbms> ";
const EXIT_MESSAGE: &str = "bye.";

pub trait ReplIo {
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()>;
    fn write_line(&mut self, line: &str) -> io::Result<()>;
    fn read_line(&mut self) -> io::Result<Option<String>>;
}

struct StreamReplIo<R, W> {
    reader: BufReader<R>,
    writer: W,
}

impl<R, W> StreamReplIo<R, W>
where
    R: Read,
    W: Write,
{
    fn new(reader: R, writer: W) -> Self {
        Self {
            reader: BufReader::new(reader),
            writer,
        }
    }
}

impl<R, W> ReplIo for StreamReplIo<R, W>
where
    R: Read,
    W: Write,
{
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
        self.writer.write_all(prompt.as_bytes())?;
        self.writer.flush()
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.writer.write_all(line.as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let read_size = self.reader.read_line(&mut line)?;

        if read_size == 0 {
            return Ok(None);
        }

        if line.ends_with('\n') {
            line.pop();

            if line.ends_with('\r') {
                line.pop();
            }
        }

        Ok(Some(line))
    }
}

pub struct StdioReplIo {
    inner: StreamReplIo<io::Stdin, io::Stdout>,
}

impl StdioReplIo {
    pub fn new() -> Self {
        Self {
            inner: StreamReplIo::new(io::stdin(), io::stdout()),
        }
    }
}

impl Default for StdioReplIo {
    fn default() -> Self {
        Self::new()
    }
}

impl ReplIo for StdioReplIo {
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
        self.inner.write_prompt(prompt)
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.inner.write_line(line)
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        self.inner.read_line()
    }
}

pub struct Client<P, L, E, I> {
    parser: P,
    planner: L,
    executor: E,
    io: I,
    prompt: String,
}

impl<P, L, E, I> Client<P, L, E, I>
where
    P: Parser,
    L: Planner,
    E: Executor,
    I: ReplIo,
{
    pub fn new(parser: P, planner: L, executor: E, io: I) -> Self {
        Self {
            parser,
            planner,
            executor,
            io,
            prompt: DEFAULT_PROMPT.to_string(),
        }
    }

    pub fn with_prompt(mut self, prompt: impl Into<String>) -> Self {
        self.prompt = prompt.into();
        self
    }

    pub fn into_io(self) -> I {
        self.io
    }

    pub fn run(&mut self) -> ClientResult<()> {
        loop {
            self.io.write_prompt(&self.prompt)?;

            let input_line = match self.io.read_line()? {
                Some(line) => line,
                None => {
                    self.io.write_line(EXIT_MESSAGE)?;
                    break;
                }
            };

            let input = input_line.trim();

            if input.is_empty() {
                continue;
            }

            if is_exit_command(input) {
                self.io.write_line(EXIT_MESSAGE)?;
                break;
            }

            match self.evaluate(input) {
                Ok(output) => self.io.write_line(&format_execution_output(&output))?,
                Err(EvaluationError::Parser(error)) => {
                    self.io.write_line(&format_parser_error(&error))?
                }
                Err(EvaluationError::Planner(error)) => {
                    self.io.write_line(&format_planner_error(&error))?
                }
                Err(EvaluationError::Executor(error)) => {
                    self.io.write_line(&format_executor_error(&error))?
                }
            }
        }

        Ok(())
    }

    fn evaluate(&mut self, sql: &str) -> Result<ExecutionOutput, EvaluationError> {
        let statement = self.parser.parse(sql).map_err(EvaluationError::Parser)?;
        let plan = self
            .planner
            .plan(statement)
            .map_err(EvaluationError::Planner)?;

        self.executor
            .execute(plan)
            .map_err(EvaluationError::Executor)
    }
}

enum EvaluationError {
    Parser(ParserError),
    Planner(PlannerError),
    Executor(ExecutorError),
}

fn is_exit_command(input: &str) -> bool {
    input.eq_ignore_ascii_case(".exit") || input.eq_ignore_ascii_case("quit")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::RecordId;
    use crate::cli::executor::{ExecutionPlan, ExecutorResult};
    use crate::cli::planner::Statement;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct ScriptedIo {
        inputs: VecDeque<String>,
        outputs: Vec<String>,
    }

    impl ScriptedIo {
        fn new(inputs: &[&str]) -> Self {
            Self {
                inputs: inputs.iter().map(|value| value.to_string()).collect(),
                outputs: Vec::new(),
            }
        }
    }

    impl ReplIo for ScriptedIo {
        fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
            self.outputs.push(prompt.to_string());
            Ok(())
        }

        fn write_line(&mut self, line: &str) -> io::Result<()> {
            self.outputs.push(line.to_string());
            Ok(())
        }

        fn read_line(&mut self) -> io::Result<Option<String>> {
            Ok(self.inputs.pop_front())
        }
    }

    struct ExitParser;

    impl Parser for ExitParser {
        fn parse(&self, _sql: &str) -> crate::cli::parser::ParserResult<Statement> {
            panic!("parse should not be called for exit commands");
        }
    }

    struct NoopPlanner;

    impl Planner for NoopPlanner {
        fn plan(&self, _statement: Statement) -> crate::cli::planner::PlannerResult<ExecutionPlan> {
            panic!("plan should not be called for exit commands");
        }
    }

    struct NoopExecutor;

    impl Executor for NoopExecutor {
        fn execute(&mut self, _plan: ExecutionPlan) -> ExecutorResult<ExecutionOutput> {
            panic!("execute should not be called for exit commands");
        }
    }

    #[test]
    fn run_stops_on_exit_command() {
        let io = ScriptedIo::new(&[".exit"]);
        let mut client = Client::new(ExitParser, NoopPlanner, NoopExecutor, io);

        client.run().expect("client should exit cleanly");
        let io = client.into_io();

        assert_eq!(
            io.outputs,
            vec![DEFAULT_PROMPT.to_string(), EXIT_MESSAGE.to_string()]
        );
    }

    #[test]
    fn format_selected_non_utf8_record_as_bytes() {
        let output = format_execution_output(&ExecutionOutput::Selected {
            record: vec![0xff, 0x00, 0x41],
        });

        assert_eq!(output, "OK: selected record=[255, 0, 65]");
    }

    #[test]
    fn format_insert_output_contains_record_id() {
        let output = format_execution_output(&ExecutionOutput::Inserted {
            record_id: RecordId::new(7, 3),
        });

        assert_eq!(output, "OK: inserted record_id=(7, 3)");
    }
}
