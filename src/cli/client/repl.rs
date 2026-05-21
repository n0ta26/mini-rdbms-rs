use crate::cli::client::ClientResult;
use crate::cli::client::formatter::{
    format_execution_output, format_executor_error, format_parser_error, format_planner_error,
};
use crate::cli::client::io::ReplIo;
use crate::cli::client::processor::{PipelineSqlProcessor, ProcessError, SqlProcessor};
use crate::cli::executor::Executor;
use crate::cli::parser::Parser;
use crate::cli::planner::Planner;

const DEFAULT_PROMPT: &str = "mini-rdbms> ";
const EXIT_MESSAGE: &str = "bye.";

pub trait RunnableClient {
    fn run(&mut self) -> ClientResult<()>;
}

pub struct Client<S, I> {
    processor: S,
    io: I,
    prompt: String,
}

impl<S, I> Client<S, I>
where
    S: SqlProcessor,
    I: ReplIo,
{
    pub fn with_processor(processor: S, io: I) -> Self {
        Self {
            processor,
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

            match self.processor.execute_sql(input) {
                Ok(output) => self.io.write_line(&format_execution_output(&output))?,
                Err(ProcessError::Parser(error)) => {
                    self.io.write_line(&format_parser_error(&error))?
                }
                Err(ProcessError::Planner(error)) => {
                    self.io.write_line(&format_planner_error(&error))?
                }
                Err(ProcessError::Executor(error)) => {
                    self.io.write_line(&format_executor_error(&error))?
                }
            }
        }

        Ok(())
    }
}

impl<P, L, E, I> Client<PipelineSqlProcessor<P, L, E>, I>
where
    P: Parser,
    L: Planner,
    E: Executor,
    I: ReplIo,
{
    pub fn new(parser: P, planner: L, executor: E, io: I) -> Self {
        Self::with_processor(PipelineSqlProcessor::new(parser, planner, executor), io)
    }
}

impl<S, I> RunnableClient for Client<S, I>
where
    S: SqlProcessor,
    I: ReplIo,
{
    fn run(&mut self) -> ClientResult<()> {
        Client::run(self)
    }
}

fn is_exit_command(input: &str) -> bool {
    input.eq_ignore_ascii_case(".exit") || input.eq_ignore_ascii_case("quit")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::access::RecordId;
    use crate::cli::executor::ExecutionOutput;
    use std::collections::VecDeque;
    use std::io;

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

    struct NoopProcessor;

    impl SqlProcessor for NoopProcessor {
        fn execute_sql(&mut self, _sql: &str) -> Result<ExecutionOutput, ProcessError> {
            panic!("execute_sql should not be called for exit commands");
        }
    }

    #[test]
    fn run_stops_on_exit_command() {
        let io = ScriptedIo::new(&[".exit"]);
        let mut client = Client::with_processor(NoopProcessor, io);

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
