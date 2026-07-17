use mini_rdbms_rs::cli::parser::{
    DeleteFromStatement, LiteralAst, Parser, ParserError, PredicateAst, Statement, SubsetSqlParser,
};

#[test]
fn delete_from_ast_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse("DELETE FROM accounts WHERE enabled = FALSE;")
        .expect("failed to parse delete from");

    assert_eq!(
        statement,
        Statement::DeleteFrom(DeleteFromStatement {
            table_name: "accounts".to_string(),
            predicate: PredicateAst {
                column_name: "enabled".to_string(),
                literal: LiteralAst::Boolean(false),
            },
        })
    );
}

#[test]
fn delete_from_without_where_is_rejected_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let error = parser
        .parse("DELETE FROM accounts")
        .expect_err("delete without where should fail");

    assert!(matches!(
        error,
        ParserError::MissingArgument {
            expected: "WHERE",
            ..
        }
    ));
}

#[test]
fn malformed_delete_from_predicate_is_rejected_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let error = parser
        .parse("DELETE FROM accounts WHERE enabled")
        .expect_err("predicate without equals should fail");

    assert!(matches!(
        error,
        ParserError::MissingArgument { expected: "=", .. }
    ));
}
