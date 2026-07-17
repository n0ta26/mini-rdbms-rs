use mini_rdbms_rs::cli::parser::{
    LiteralAst, Parser, ParserError, PredicateAst, ProjectionAst, SelectFromStatement, Statement,
    SubsetSqlParser,
};

#[test]
fn select_from_ast_with_predicate_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse("SELECT id, name FROM accounts WHERE enabled = TRUE;")
        .expect("failed to parse select from");

    assert_eq!(
        statement,
        Statement::SelectFrom(SelectFromStatement {
            table_name: "accounts".to_string(),
            projections: vec![
                ProjectionAst {
                    column_name: "id".to_string(),
                },
                ProjectionAst {
                    column_name: "name".to_string(),
                },
            ],
            predicate: Some(PredicateAst {
                column_name: "enabled".to_string(),
                literal: LiteralAst::Boolean(true),
            }),
        })
    );
}

#[test]
fn select_from_ast_without_predicate_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse("SELECT id FROM accounts")
        .expect("failed to parse select from");

    assert_eq!(
        statement,
        Statement::SelectFrom(SelectFromStatement {
            table_name: "accounts".to_string(),
            projections: vec![ProjectionAst {
                column_name: "id".to_string(),
            }],
            predicate: None,
        })
    );
}

#[test]
fn malformed_select_from_is_rejected_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let error = parser
        .parse("SELECT id, FROM accounts")
        .expect_err("trailing comma should fail");

    assert!(matches!(
        error,
        ParserError::MissingArgument {
            expected: "projection column",
            ..
        }
    ));
}
