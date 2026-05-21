use crate::cli::parser::{ParserResult, Statement};

pub trait Parser {
    fn parse(&self, sql: &str) -> ParserResult<Statement>;
}
