use mini_rdbms_rs::catalog::{Catalog, ColumnSchema, ColumnType, TableId, TableSchema};
use mini_rdbms_rs::cli::binder::{Binder, BoundStatement};
use mini_rdbms_rs::cli::parser::{LiteralAst, Parser, SubsetSqlParser};

fn accounts_catalog() -> Catalog {
    Catalog::from_tables([TableSchema::new(
        10,
        "accounts",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(2, "name", ColumnType::Text, true, None),
            ColumnSchema::new(3, "enabled", ColumnType::Bool, false, None),
        ],
    )
    .unwrap()])
    .unwrap()
}

#[test]
fn parses_and_binds_select_from_statement() {
    let catalog = accounts_catalog();
    let parser = SubsetSqlParser::new();
    let binder = Binder::new(&catalog);

    let statement = parser
        .parse("SELECT id, name FROM accounts WHERE enabled = TRUE;")
        .expect("failed to parse select from");
    let bound = binder.bind(statement).expect("failed to bind select from");

    let BoundStatement::SelectFrom(bound) = bound else {
        panic!("expected bound select from statement");
    };
    assert_eq!(bound.table.table_id, TableId::new(10));
    assert_eq!(
        bound
            .projections
            .iter()
            .map(|column| column.column_id)
            .collect::<Vec<_>>(),
        vec![1, 2]
    );
    assert_eq!(bound.predicate.unwrap().literal, LiteralAst::Boolean(true));
}
