use mini_rdbms_rs::catalog::{Catalog, ColumnSchema, ColumnType, TableSchema};
use mini_rdbms_rs::cli::binder::{Binder, BoundStatement};
use mini_rdbms_rs::cli::parser::{LiteralAst, Parser, SubsetSqlParser};
use mini_rdbms_rs::cli::planner::{PlannerError, TypeChecker};

fn accounts_catalog() -> Catalog {
    Catalog::from_tables([TableSchema::new(
        10,
        "accounts",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(
                2,
                "name",
                ColumnType::Text,
                true,
                Some("'anonymous'".to_owned()),
            ),
            ColumnSchema::new(
                3,
                "enabled",
                ColumnType::Bool,
                false,
                Some("TRUE".to_owned()),
            ),
        ],
    )
    .unwrap()])
    .unwrap()
}

#[test]
fn parses_binds_and_type_checks_an_insert_with_defaults() {
    let catalog = accounts_catalog();
    let parser = SubsetSqlParser::new();
    let binder = Binder::new(&catalog);
    let checker = TypeChecker::new();

    let statement = parser
        .parse("INSERT INTO accounts (id) VALUES (7);")
        .expect("failed to parse insert");
    let bound = binder.bind(statement).expect("failed to bind insert");
    let checked = checker.check(bound).expect("failed to check insert");

    let BoundStatement::InsertInto(checked) = checked else {
        panic!("expected checked insert into statement");
    };
    assert_eq!(
        checked.values,
        vec![
            LiteralAst::Number(7),
            LiteralAst::String(b"anonymous".to_vec()),
            LiteralAst::Boolean(true),
        ]
    );
}

#[test]
fn reports_a_predicate_type_mismatch_after_parsing_and_binding() {
    let catalog = accounts_catalog();
    let parser = SubsetSqlParser::new();
    let binder = Binder::new(&catalog);
    let checker = TypeChecker::new();

    let statement = parser
        .parse("SELECT id FROM accounts WHERE enabled = 'true';")
        .expect("failed to parse select");
    let bound = binder.bind(statement).expect("failed to bind select");
    let result = checker.check(bound);

    assert_eq!(
        result,
        Err(PlannerError::TypeMismatch {
            table_name: "accounts".to_owned(),
            column_name: "enabled".to_owned(),
            expected: ColumnType::Bool,
            actual: ColumnType::Text,
        })
    );
}
