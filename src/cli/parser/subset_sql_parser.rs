use crate::cli::parser::lexer::{Lexer, Symbol, Token, TokenKind};
use crate::cli::parser::{
    ColumnDefinitionAst, CreateTableStatement, DeleteFromStatement, DeleteStatement,
    FilterExpression, InsertIntoStatement, InsertStatement, LiteralAst, Parser, ParserError,
    ParserResult, PredicateAst, ProjectionAst, RecordIdLiteral, SelectFromStatement,
    SelectStatement, Statement,
};

#[derive(Debug, Clone, Copy, Default)]
pub struct SubsetSqlParser;

impl SubsetSqlParser {
    pub fn new() -> Self {
        Self
    }
}

impl Parser for SubsetSqlParser {
    fn parse(&self, sql: &str) -> ParserResult<Statement> {
        parse_sql(sql)
    }
}

pub fn parse_sql(sql: &str) -> ParserResult<Statement> {
    let tokens = Lexer::tokenize(sql)?;
    let mut parser = TokenParser::new(tokens);
    parser.parse_statement()
}

pub(crate) fn parse_literal(sql: &str) -> ParserResult<LiteralAst> {
    let tokens = Lexer::tokenize(sql)?;
    let mut parser = TokenParser::new(tokens);
    let literal = parser.expect_literal("literal")?;

    parser.consume_symbol(Symbol::Semicolon);

    if !parser.is_eof() {
        return Err(ParserError::UnsupportedSyntax {
            position: parser.current().position,
            message: "trailing tokens are not supported".to_string(),
        });
    }

    Ok(literal)
}

struct TokenParser {
    tokens: Vec<Token>,
    cursor: usize,
}

impl TokenParser {
    fn new(tokens: Vec<Token>) -> Self {
        Self { tokens, cursor: 0 }
    }

    fn parse_statement(&mut self) -> ParserResult<Statement> {
        let statement = match self.peek_word() {
            Some(word) if word.eq_ignore_ascii_case("CREATE") => {
                self.advance();
                self.parse_create_table()?
            }
            Some(word) if word.eq_ignore_ascii_case("INSERT") => {
                self.advance();
                self.parse_insert()?
            }
            Some(word) if word.eq_ignore_ascii_case("SELECT") => {
                self.advance();
                self.parse_select()?
            }
            Some(word) if word.eq_ignore_ascii_case("DELETE") => {
                self.advance();
                self.parse_delete()?
            }
            Some(word) => {
                return Err(ParserError::UnsupportedSyntax {
                    position: self.current().position,
                    message: format!("statement '{word}' is not supported"),
                });
            }
            None => return Err(self.missing_argument("statement")),
        };

        if self.consume_symbol(Symbol::Semicolon) {
            // optional statement terminator
        }

        if !self.is_eof() {
            return Err(ParserError::UnsupportedSyntax {
                position: self.current().position,
                message: "trailing tokens are not supported".to_string(),
            });
        }

        Ok(statement)
    }

    fn parse_create_table(&mut self) -> ParserResult<Statement> {
        self.expect_keyword("TABLE")?;
        let table_name = self.expect_identifier("table name")?;
        self.expect_symbol(Symbol::LeftParen)?;

        if self.matches_symbol(Symbol::RightParen) {
            return Err(self.missing_argument("column definition"));
        }

        let mut columns = Vec::new();
        loop {
            columns.push(self.parse_column_definition()?);

            if self.consume_symbol(Symbol::Comma) {
                if self.matches_symbol(Symbol::RightParen) || self.is_eof() {
                    return Err(self.missing_argument("column definition"));
                }
                continue;
            }

            self.expect_symbol(Symbol::RightParen)?;
            break;
        }

        Ok(Statement::CreateTable(CreateTableStatement {
            table_name,
            columns,
        }))
    }

    fn parse_column_definition(&mut self) -> ParserResult<ColumnDefinitionAst> {
        let name = self.expect_identifier("column name")?;
        let type_name = self.expect_identifier("column type")?;

        let nullable = if self.consume_keyword("NOT") {
            self.expect_keyword("NULL")?;
            false
        } else {
            true
        };

        let default_literal = if self.consume_keyword("DEFAULT") {
            Some(self.expect_literal("default literal")?)
        } else {
            None
        };

        Ok(ColumnDefinitionAst {
            name,
            type_name,
            nullable,
            default_literal,
        })
    }

    fn parse_insert(&mut self) -> ParserResult<Statement> {
        if self.consume_keyword("INTO") {
            return self.parse_insert_into();
        }

        self.expect_keyword("VALUES")?;
        self.expect_symbol(Symbol::LeftParen)?;
        let record = self.expect_record_literal()?;
        self.expect_symbol(Symbol::RightParen)?;

        Ok(Statement::Insert(InsertStatement { record }))
    }

    fn parse_insert_into(&mut self) -> ParserResult<Statement> {
        let table_name = self.expect_identifier("table name")?;
        let columns = if self.consume_symbol(Symbol::LeftParen) {
            let columns = self.parse_identifier_list("column name")?;
            self.expect_symbol(Symbol::RightParen)?;
            columns
        } else {
            Vec::new()
        };

        self.expect_keyword("VALUES")?;
        self.expect_symbol(Symbol::LeftParen)?;
        let values = self.parse_literal_list("value literal")?;
        self.expect_symbol(Symbol::RightParen)?;

        Ok(Statement::InsertInto(InsertIntoStatement {
            table_name,
            columns,
            values,
        }))
    }

    fn parse_select(&mut self) -> ParserResult<Statement> {
        if self.consume_keyword("WHERE") {
            let filter = self.parse_record_id_filter()?;
            return Ok(Statement::Select(SelectStatement { filter }));
        }

        self.parse_select_from()
    }

    fn parse_select_from(&mut self) -> ParserResult<Statement> {
        let projections = self.parse_projection_list()?;
        self.expect_keyword("FROM")?;
        let table_name = self.expect_identifier("table name")?;
        let predicate = if self.consume_keyword("WHERE") {
            Some(self.parse_predicate()?)
        } else {
            None
        };

        Ok(Statement::SelectFrom(SelectFromStatement {
            table_name,
            projections,
            predicate,
        }))
    }

    fn parse_projection_list(&mut self) -> ParserResult<Vec<ProjectionAst>> {
        if self.matches_keyword("FROM") {
            return Err(self.missing_argument("projection column"));
        }

        let mut projections = vec![ProjectionAst {
            column_name: self.expect_identifier("projection column")?,
        }];

        while self.consume_symbol(Symbol::Comma) {
            if self.matches_keyword("FROM") {
                return Err(self.missing_argument("projection column"));
            }
            projections.push(ProjectionAst {
                column_name: self.expect_identifier("projection column")?,
            });
        }

        Ok(projections)
    }

    fn parse_predicate(&mut self) -> ParserResult<PredicateAst> {
        let column_name = self.expect_identifier("predicate column")?;
        self.expect_symbol(Symbol::Equals)?;
        let literal = self.expect_literal("predicate literal")?;

        Ok(PredicateAst {
            column_name,
            literal,
        })
    }

    fn parse_delete(&mut self) -> ParserResult<Statement> {
        if self.consume_keyword("FROM") {
            return self.parse_delete_from();
        }

        self.expect_keyword("WHERE")?;
        let filter = self.parse_record_id_filter()?;

        Ok(Statement::Delete(DeleteStatement { filter }))
    }

    fn parse_delete_from(&mut self) -> ParserResult<Statement> {
        let table_name = self.expect_identifier("table name")?;
        self.expect_keyword("WHERE")?;
        let predicate = self.parse_predicate()?;

        Ok(Statement::DeleteFrom(DeleteFromStatement {
            table_name,
            predicate,
        }))
    }

    fn parse_record_id_filter(&mut self) -> ParserResult<FilterExpression> {
        self.expect_keyword("RECORD_ID")?;
        self.expect_symbol(Symbol::Equals)?;
        self.expect_symbol(Symbol::LeftParen)?;
        let page_id = self.expect_number("page_id")?;
        self.expect_symbol(Symbol::Comma)?;
        let slot_id = self.expect_number("slot_id")?;
        self.expect_symbol(Symbol::RightParen)?;

        Ok(FilterExpression::RecordIdEquals(RecordIdLiteral::new(
            page_id, slot_id,
        )))
    }

    fn expect_record_literal(&mut self) -> ParserResult<Vec<u8>> {
        match &self.current().kind {
            TokenKind::StringLiteral(value) => {
                let value = value.clone();
                self.advance();
                Ok(value)
            }
            TokenKind::Eof | TokenKind::Symbol(Symbol::RightParen) => {
                Err(self.missing_argument("record string literal"))
            }
            _ => Err(self.unexpected_token("record string literal")),
        }
    }

    fn parse_identifier_list(&mut self, argument_name: &'static str) -> ParserResult<Vec<String>> {
        let mut identifiers = vec![self.expect_identifier(argument_name)?];

        while self.consume_symbol(Symbol::Comma) {
            identifiers.push(self.expect_identifier(argument_name)?);
        }

        Ok(identifiers)
    }

    fn parse_literal_list(&mut self, argument_name: &'static str) -> ParserResult<Vec<LiteralAst>> {
        let mut literals = vec![self.expect_literal(argument_name)?];

        while self.consume_symbol(Symbol::Comma) {
            literals.push(self.expect_literal(argument_name)?);
        }

        Ok(literals)
    }

    fn expect_number(&mut self, argument_name: &'static str) -> ParserResult<u64> {
        match self.current().kind {
            TokenKind::Number(value) => {
                self.advance();
                Ok(value)
            }
            TokenKind::Eof
            | TokenKind::Symbol(Symbol::Semicolon)
            | TokenKind::Symbol(Symbol::RightParen)
            | TokenKind::Symbol(Symbol::Comma) => Err(self.missing_argument(argument_name)),
            _ => Err(self.unexpected_token(argument_name)),
        }
    }

    fn expect_identifier(&mut self, argument_name: &'static str) -> ParserResult<String> {
        match &self.current().kind {
            TokenKind::Word(identifier) => {
                let identifier = identifier.clone();
                self.advance();
                Ok(identifier)
            }
            TokenKind::Eof
            | TokenKind::Symbol(Symbol::Semicolon)
            | TokenKind::Symbol(Symbol::LeftParen)
            | TokenKind::Symbol(Symbol::RightParen)
            | TokenKind::Symbol(Symbol::Comma) => Err(self.missing_argument(argument_name)),
            _ => Err(self.unexpected_token(argument_name)),
        }
    }

    fn expect_literal(&mut self, argument_name: &'static str) -> ParserResult<LiteralAst> {
        let literal = match &self.current().kind {
            TokenKind::Number(value) => LiteralAst::Number(*value),
            TokenKind::StringLiteral(value) => LiteralAst::String(value.clone()),
            TokenKind::Word(word) if word.eq_ignore_ascii_case("TRUE") => LiteralAst::Boolean(true),
            TokenKind::Word(word) if word.eq_ignore_ascii_case("FALSE") => {
                LiteralAst::Boolean(false)
            }
            TokenKind::Word(word) if word.eq_ignore_ascii_case("NULL") => LiteralAst::Null,
            TokenKind::Eof
            | TokenKind::Symbol(Symbol::Semicolon)
            | TokenKind::Symbol(Symbol::RightParen)
            | TokenKind::Symbol(Symbol::Comma) => return Err(self.missing_argument(argument_name)),
            _ => return Err(self.unexpected_token(argument_name)),
        };

        self.advance();
        Ok(literal)
    }

    fn expect_keyword(&mut self, expected: &'static str) -> ParserResult<()> {
        match &self.current().kind {
            TokenKind::Word(word) if word.eq_ignore_ascii_case(expected) => {
                self.advance();
                Ok(())
            }
            TokenKind::Eof | TokenKind::Symbol(Symbol::Semicolon) => {
                Err(self.missing_argument(expected))
            }
            _ => Err(self.unexpected_token(expected)),
        }
    }

    fn expect_symbol(&mut self, expected: Symbol) -> ParserResult<()> {
        match self.current().kind {
            TokenKind::Symbol(symbol) if symbol == expected => {
                self.advance();
                Ok(())
            }
            TokenKind::Eof => Err(self.missing_argument(expected.as_display_text())),
            _ => Err(self.unexpected_token(expected.as_display_text())),
        }
    }

    fn consume_symbol(&mut self, expected: Symbol) -> bool {
        match self.current().kind {
            TokenKind::Symbol(symbol) if symbol == expected => {
                self.advance();
                true
            }
            _ => false,
        }
    }

    fn consume_keyword(&mut self, expected: &str) -> bool {
        match &self.current().kind {
            TokenKind::Word(word) if word.eq_ignore_ascii_case(expected) => {
                self.advance();
                true
            }
            _ => false,
        }
    }

    fn matches_symbol(&self, expected: Symbol) -> bool {
        matches!(self.current().kind, TokenKind::Symbol(symbol) if symbol == expected)
    }

    fn matches_keyword(&self, expected: &str) -> bool {
        matches!(&self.current().kind, TokenKind::Word(word) if word.eq_ignore_ascii_case(expected))
    }

    fn peek_word(&self) -> Option<&str> {
        match &self.current().kind {
            TokenKind::Word(word) => Some(word),
            _ => None,
        }
    }

    fn missing_argument(&self, expected: &'static str) -> ParserError {
        ParserError::MissingArgument {
            position: self.current().position,
            expected,
        }
    }

    fn unexpected_token(&self, expected: &'static str) -> ParserError {
        ParserError::UnexpectedToken {
            position: self.current().position,
            expected,
            found: self.current().kind.as_display_text(),
        }
    }

    fn is_eof(&self) -> bool {
        matches!(self.current().kind, TokenKind::Eof)
    }

    fn advance(&mut self) {
        if self.cursor + 1 < self.tokens.len() {
            self.cursor += 1;
        }
    }

    fn current(&self) -> &Token {
        &self.tokens[self.cursor]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_create_table_statement() {
        let parsed = parse_sql(
            "CREATE TABLE users (\
                id INT64 NOT NULL, \
                display_name TEXT DEFAULT 'guest', \
                active BOOL NOT NULL DEFAULT true, \
                retry_count INT64 DEFAULT 3, \
                note TEXT DEFAULT NULL\
            );",
        )
        .expect("parse create table");

        assert_eq!(
            parsed,
            Statement::CreateTable(CreateTableStatement {
                table_name: "users".to_string(),
                columns: vec![
                    ColumnDefinitionAst {
                        name: "id".to_string(),
                        type_name: "INT64".to_string(),
                        nullable: false,
                        default_literal: None,
                    },
                    ColumnDefinitionAst {
                        name: "display_name".to_string(),
                        type_name: "TEXT".to_string(),
                        nullable: true,
                        default_literal: Some(LiteralAst::String(b"guest".to_vec())),
                    },
                    ColumnDefinitionAst {
                        name: "active".to_string(),
                        type_name: "BOOL".to_string(),
                        nullable: false,
                        default_literal: Some(LiteralAst::Boolean(true)),
                    },
                    ColumnDefinitionAst {
                        name: "retry_count".to_string(),
                        type_name: "INT64".to_string(),
                        nullable: true,
                        default_literal: Some(LiteralAst::Number(3)),
                    },
                    ColumnDefinitionAst {
                        name: "note".to_string(),
                        type_name: "TEXT".to_string(),
                        nullable: true,
                        default_literal: Some(LiteralAst::Null),
                    },
                ],
            })
        );
    }

    #[test]
    fn parse_create_table_statement_case_insensitive() {
        let parsed = parse_sql("create table events (enabled bool not null default FALSE)")
            .expect("parse create table");

        assert_eq!(
            parsed,
            Statement::CreateTable(CreateTableStatement {
                table_name: "events".to_string(),
                columns: vec![ColumnDefinitionAst {
                    name: "enabled".to_string(),
                    type_name: "bool".to_string(),
                    nullable: false,
                    default_literal: Some(LiteralAst::Boolean(false)),
                }],
            })
        );
    }

    #[test]
    fn parse_create_table_defers_semantic_validation() {
        let parsed = parse_sql("CREATE TABLE samples (value CUSTOM, value CUSTOM)")
            .expect("syntax should be valid");

        let Statement::CreateTable(statement) = parsed else {
            panic!("expected create table statement");
        };
        assert_eq!(statement.columns.len(), 2);
        assert!(
            statement
                .columns
                .iter()
                .all(|column| column.type_name == "CUSTOM")
        );
    }

    #[test]
    fn parse_create_table_rejects_empty_column_list() {
        let error = parse_sql("CREATE TABLE users ()").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::MissingArgument {
                position: 20,
                expected: "column definition",
            }
        );
    }

    #[test]
    fn parse_create_table_rejects_trailing_comma() {
        let error = parse_sql("CREATE TABLE users (id INT64,)").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::MissingArgument {
                position: 29,
                expected: "column definition",
            }
        );
    }

    #[test]
    fn parse_create_table_rejects_missing_column_type() {
        let error = parse_sql("CREATE TABLE users (id)").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::MissingArgument {
                position: 22,
                expected: "column type",
            }
        );
    }

    #[test]
    fn parse_create_table_rejects_incomplete_not_null_constraint() {
        let error =
            parse_sql("CREATE TABLE users (id INT64 NOT DEFAULT 1)").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: "NULL",
                found,
                ..
            } if found == "DEFAULT"
        ));
    }

    #[test]
    fn parse_create_table_rejects_missing_default_literal() {
        let error = parse_sql("CREATE TABLE users (id INT64 DEFAULT)").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "default literal",
                ..
            }
        ));
    }

    #[test]
    fn parse_create_table_rejects_non_literal_default() {
        let error = parse_sql("CREATE TABLE users (created_at TEXT DEFAULT current_time)")
            .expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: "default literal",
                found,
                ..
            } if found == "current_time"
        ));
    }

    #[test]
    fn parse_insert_statement() {
        let parsed = parse_sql("INSERT VALUES ('hello');").expect("parse insert");

        assert_eq!(
            parsed,
            Statement::Insert(InsertStatement {
                record: b"hello".to_vec(),
            })
        );
    }

    #[test]
    fn parse_insert_into_statement_with_columns() {
        let parsed = parse_sql(
            "INSERT INTO users (id, name, active, note) \
             VALUES (1, 'Alice', true, NULL);",
        )
        .expect("parse insert into");

        assert_eq!(
            parsed,
            Statement::InsertInto(InsertIntoStatement {
                table_name: "users".to_string(),
                columns: vec![
                    "id".to_string(),
                    "name".to_string(),
                    "active".to_string(),
                    "note".to_string(),
                ],
                values: vec![
                    LiteralAst::Number(1),
                    LiteralAst::String(b"Alice".to_vec()),
                    LiteralAst::Boolean(true),
                    LiteralAst::Null,
                ],
            })
        );
    }

    #[test]
    fn parse_insert_into_statement_without_columns_case_insensitively() {
        let parsed = parse_sql("insert into audit_log values ('created', FALSE, 2)")
            .expect("parse insert into");

        assert_eq!(
            parsed,
            Statement::InsertInto(InsertIntoStatement {
                table_name: "audit_log".to_string(),
                columns: vec![],
                values: vec![
                    LiteralAst::String(b"created".to_vec()),
                    LiteralAst::Boolean(false),
                    LiteralAst::Number(2),
                ],
            })
        );
    }

    #[test]
    fn parse_insert_into_defers_column_value_count_validation() {
        let parsed =
            parse_sql("INSERT INTO users (id, name) VALUES (1)").expect("syntax should be valid");

        let Statement::InsertInto(statement) = parsed else {
            panic!("expected insert into statement");
        };
        assert_eq!(statement.columns.len(), 2);
        assert_eq!(statement.values.len(), 1);
    }

    #[test]
    fn parse_insert_into_rejects_empty_column_list() {
        let error = parse_sql("INSERT INTO users () VALUES (1)").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "column name",
                ..
            }
        ));
    }

    #[test]
    fn parse_insert_into_rejects_trailing_column_comma() {
        let error = parse_sql("INSERT INTO users (id,) VALUES (1)").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "column name",
                ..
            }
        ));
    }

    #[test]
    fn parse_insert_into_rejects_empty_value_list() {
        let error = parse_sql("INSERT INTO users (id) VALUES ()").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "value literal",
                ..
            }
        ));
    }

    #[test]
    fn parse_insert_into_rejects_trailing_value_comma() {
        let error = parse_sql("INSERT INTO users (id) VALUES (1,)").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "value literal",
                ..
            }
        ));
    }

    #[test]
    fn parse_insert_into_rejects_missing_column_comma() {
        let error =
            parse_sql("INSERT INTO users (id name) VALUES (1, 'Alice')").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: ")",
                found,
                ..
            } if found == "name"
        ));
    }

    #[test]
    fn parse_insert_into_rejects_missing_value_comma() {
        let error =
            parse_sql("INSERT INTO users (id, name) VALUES (1 'Alice')").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: ")",
                found,
                ..
            } if found == "string literal"
        ));
    }

    #[test]
    fn parse_select_statement_case_insensitive() {
        let parsed = parse_sql("select where record_id = (3, 9)").expect("parse select");

        assert_eq!(
            parsed,
            Statement::Select(SelectStatement {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(3, 9)),
            })
        );
    }

    #[test]
    fn parse_select_from_statement_with_predicate() {
        let parsed = parse_sql("SELECT id, display_name FROM users WHERE display_name = 'Alice';")
            .expect("parse select from");

        assert_eq!(
            parsed,
            Statement::SelectFrom(SelectFromStatement {
                table_name: "users".to_string(),
                projections: vec![
                    ProjectionAst {
                        column_name: "id".to_string(),
                    },
                    ProjectionAst {
                        column_name: "display_name".to_string(),
                    },
                ],
                predicate: Some(PredicateAst {
                    column_name: "display_name".to_string(),
                    literal: LiteralAst::String(b"Alice".to_vec()),
                }),
            })
        );
    }

    #[test]
    fn parse_select_from_statement_without_predicate_case_insensitively() {
        let parsed = parse_sql("select event_id, payload from audit_log")
            .expect("parse select from without predicate");

        assert_eq!(
            parsed,
            Statement::SelectFrom(SelectFromStatement {
                table_name: "audit_log".to_string(),
                projections: vec![
                    ProjectionAst {
                        column_name: "event_id".to_string(),
                    },
                    ProjectionAst {
                        column_name: "payload".to_string(),
                    },
                ],
                predicate: None,
            })
        );
    }

    #[test]
    fn parse_select_from_rejects_empty_projection_list() {
        let error = parse_sql("SELECT FROM users").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "projection column",
                ..
            }
        ));
    }

    #[test]
    fn parse_select_from_rejects_trailing_projection_comma() {
        let error = parse_sql("SELECT id, FROM users").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "projection column",
                ..
            }
        ));
    }

    #[test]
    fn parse_select_from_rejects_missing_from_clause() {
        let error = parse_sql("SELECT id users").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: "FROM",
                found,
                ..
            } if found == "users"
        ));
    }

    #[test]
    fn parse_select_from_rejects_missing_table_name() {
        let error = parse_sql("SELECT id FROM").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "table name",
                ..
            }
        ));
    }

    #[test]
    fn parse_select_from_rejects_missing_predicate_column() {
        let error = parse_sql("SELECT id FROM users WHERE").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "predicate column",
                ..
            }
        ));
    }

    #[test]
    fn parse_select_from_rejects_missing_predicate_equals() {
        let error = parse_sql("SELECT id FROM users WHERE id 1").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnexpectedToken {
                expected: "=",
                found,
                ..
            } if found == "1"
        ));
    }

    #[test]
    fn parse_select_from_rejects_missing_predicate_literal() {
        let error = parse_sql("SELECT id FROM users WHERE id =").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "predicate literal",
                ..
            }
        ));
    }

    #[test]
    fn parse_select_from_rejects_compound_predicate() {
        let error = parse_sql("SELECT id FROM users WHERE id = 1 AND active = TRUE")
            .expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnsupportedSyntax { message, .. }
                if message == "trailing tokens are not supported"
        ));
    }

    #[test]
    fn parse_delete_from_statement() {
        let parsed = parse_sql("DELETE FROM users WHERE display_name = 'Alice';")
            .expect("parse delete from");

        assert_eq!(
            parsed,
            Statement::DeleteFrom(DeleteFromStatement {
                table_name: "users".to_string(),
                predicate: PredicateAst {
                    column_name: "display_name".to_string(),
                    literal: LiteralAst::String(b"Alice".to_vec()),
                },
            })
        );
    }

    #[test]
    fn parse_delete_from_statement_case_insensitively() {
        let parsed = parse_sql("delete from audit_log where archived = true")
            .expect("parse delete from case insensitively");

        assert_eq!(
            parsed,
            Statement::DeleteFrom(DeleteFromStatement {
                table_name: "audit_log".to_string(),
                predicate: PredicateAst {
                    column_name: "archived".to_string(),
                    literal: LiteralAst::Boolean(true),
                },
            })
        );
    }

    #[test]
    fn parse_delete_from_rejects_missing_where_clause() {
        let error = parse_sql("DELETE FROM users").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "WHERE",
                ..
            }
        ));
    }

    #[test]
    fn parse_delete_from_rejects_missing_predicate_literal() {
        let error = parse_sql("DELETE FROM users WHERE id =").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::MissingArgument {
                expected: "predicate literal",
                ..
            }
        ));
    }

    #[test]
    fn parse_delete_from_rejects_compound_predicate() {
        let error =
            parse_sql("DELETE FROM users WHERE id = 1 AND active = TRUE").expect_err("should fail");

        assert!(matches!(
            error,
            ParserError::UnsupportedSyntax { message, .. }
                if message == "trailing tokens are not supported"
        ));
    }

    #[test]
    fn parse_delete_statement_with_spaces_and_semicolon() {
        let parsed = parse_sql("  DELETE WHERE RECORD_ID = (8, 1) ; ").expect("parse delete");

        assert_eq!(
            parsed,
            Statement::Delete(DeleteStatement {
                filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(8, 1)),
            })
        );
    }

    #[test]
    fn parse_insert_with_escaped_quote() {
        let parsed = parse_sql("INSERT VALUES ('O''Reilly')").expect("parse insert");

        assert_eq!(
            parsed,
            Statement::Insert(InsertStatement {
                record: b"O'Reilly".to_vec(),
            })
        );
    }

    #[test]
    fn parse_returns_invalid_token_error() {
        let error = parse_sql("SELECT WHERE RECORD_ID = (1, 2) $").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::InvalidToken {
                position: 32,
                token: "$".to_string(),
            }
        );
    }

    #[test]
    fn parse_returns_missing_argument_error() {
        let error = parse_sql("DELETE WHERE RECORD_ID = (1, )").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::MissingArgument {
                position: 29,
                expected: "slot_id",
            }
        );
    }

    #[test]
    fn parse_returns_unsupported_syntax_error() {
        let error = parse_sql("UPDATE VALUES ('abc')").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::UnsupportedSyntax {
                position: 0,
                message: "statement 'UPDATE' is not supported".to_string(),
            }
        );
    }

    #[test]
    fn parse_returns_error_for_trailing_tokens() {
        let error = parse_sql("INSERT VALUES ('abc') trailing").expect_err("should fail");

        assert_eq!(
            error,
            ParserError::UnsupportedSyntax {
                position: 22,
                message: "trailing tokens are not supported".to_string(),
            }
        );
    }

    #[test]
    fn parse_via_parser_trait_object() {
        let parser: &dyn Parser = &SubsetSqlParser::new();
        let parsed = parser.parse("INSERT VALUES ('abc')").expect("parse insert");

        assert_eq!(
            parsed,
            Statement::Insert(InsertStatement {
                record: b"abc".to_vec(),
            })
        );
    }
}
