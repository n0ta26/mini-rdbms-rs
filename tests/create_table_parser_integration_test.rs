use mini_rdbms_rs::cli::parser::{
    ColumnDefinitionAst, CreateTableStatement, LiteralAst, Parser, ParserError, Statement,
    SubsetSqlParser,
};

#[test]
fn create_table_ast_is_available_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let statement = parser
        .parse(
            "CREATE TABLE accounts (\
                id INT64 NOT NULL, \
                name TEXT DEFAULT 'anonymous', \
                enabled BOOL NOT NULL DEFAULT TRUE\
            );",
        )
        .expect("failed to parse create table");

    assert_eq!(
        statement,
        Statement::CreateTable(CreateTableStatement {
            table_name: "accounts".to_string(),
            columns: vec![
                ColumnDefinitionAst {
                    name: "id".to_string(),
                    type_name: "INT64".to_string(),
                    nullable: false,
                    default_literal: None,
                },
                ColumnDefinitionAst {
                    name: "name".to_string(),
                    type_name: "TEXT".to_string(),
                    nullable: true,
                    default_literal: Some(LiteralAst::String(b"anonymous".to_vec())),
                },
                ColumnDefinitionAst {
                    name: "enabled".to_string(),
                    type_name: "BOOL".to_string(),
                    nullable: false,
                    default_literal: Some(LiteralAst::Boolean(true)),
                },
            ],
        })
    );
}

#[test]
fn malformed_create_table_is_rejected_through_public_parser_api() {
    let parser = SubsetSqlParser::new();

    let error = parser
        .parse("CREATE TABLE accounts (id INT64,)")
        .expect_err("trailing comma should fail");

    assert_eq!(
        error,
        ParserError::MissingArgument {
            position: 32,
            expected: "column definition",
        }
    );
}
