use mini_rdbms_rs::cli::parser::{
    InsertIntoStatement, LiteralAst, Parser, ParserError, Statement, SubsetSqlParser,
};

#[test]
fn insert_into_ast_with_columns_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse("INSERT INTO accounts (id, name, enabled) VALUES (7, 'Alice', TRUE);")
        .expect("failed to parse insert into");

    assert_eq!(
        statement,
        Statement::InsertInto(InsertIntoStatement {
            table_name: "accounts".to_string(),
            columns: vec!["id".to_string(), "name".to_string(), "enabled".to_string(),],
            values: vec![
                LiteralAst::Number(7),
                LiteralAst::String(b"Alice".to_vec()),
                LiteralAst::Boolean(true),
            ],
        })
    );
}

#[test]
fn insert_into_ast_without_columns_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse("INSERT INTO accounts VALUES (7, 'Alice', NULL)")
        .expect("failed to parse insert into");

    assert_eq!(
        statement,
        Statement::InsertInto(InsertIntoStatement {
            table_name: "accounts".to_string(),
            columns: vec![],
            values: vec![
                LiteralAst::Number(7),
                LiteralAst::String(b"Alice".to_vec()),
                LiteralAst::Null,
            ],
        })
    );
}

#[test]
fn malformed_insert_into_is_rejected_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let error = parser
        .parse("INSERT INTO accounts (id, name) VALUES (7,)")
        .expect_err("trailing comma should fail");

    assert!(matches!(
        error,
        ParserError::MissingArgument {
            expected: "value literal",
            ..
        }
    ));
}
