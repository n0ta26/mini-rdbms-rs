use mini_rdbms_rs::catalog::{Catalog, ColumnSchema, ColumnType, TableId, TableSchema};
use mini_rdbms_rs::cli::binder::{Binder, BoundColumnRef};
use mini_rdbms_rs::cli::parser::{ColumnDefinitionAst, LiteralAst, Parser, SubsetSqlParser};
use mini_rdbms_rs::cli::planner::{
    InsertValue, LogicalExpression, LogicalPlan, LogicalPlanner, TypeChecker,
};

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

fn column(column_id: u64, data_type: ColumnType, nullable: bool) -> BoundColumnRef {
    BoundColumnRef {
        table_id: TableId::new(10),
        column_id,
        data_type,
        nullable,
    }
}

fn plan(sql: &str, catalog: &Catalog) -> LogicalPlan {
    let statement = SubsetSqlParser::new()
        .parse(sql)
        .expect("failed to parse statement");
    let bound = Binder::new(catalog)
        .bind(statement)
        .expect("failed to bind statement");
    let checked = TypeChecker::new()
        .check(bound)
        .expect("failed to type check statement");

    LogicalPlanner::new()
        .plan(checked)
        .expect("failed to build logical plan")
}

#[test]
fn plans_create_table() {
    let plan = plan(
        "CREATE TABLE audit_logs (id INT64 NOT NULL, note TEXT);",
        &Catalog::new(),
    );

    assert_eq!(
        plan,
        LogicalPlan::CreateTable {
            table_name: "audit_logs".to_owned(),
            columns: vec![
                ColumnDefinitionAst {
                    name: "id".to_owned(),
                    type_name: "INT64".to_owned(),
                    nullable: false,
                    default_literal: None,
                },
                ColumnDefinitionAst {
                    name: "note".to_owned(),
                    type_name: "TEXT".to_owned(),
                    nullable: true,
                    default_literal: None,
                },
            ],
        }
    );
}

#[test]
fn plans_insert_row_with_resolved_columns() {
    let catalog = accounts_catalog();
    let plan = plan(
        "INSERT INTO accounts (name, id) VALUES ('Alice', 7);",
        &catalog,
    );

    assert_eq!(
        plan,
        LogicalPlan::InsertRow {
            table_id: TableId::new(10),
            values: vec![
                InsertValue {
                    column: column(1, ColumnType::Int64, false),
                    value: LogicalExpression::Literal {
                        value: LiteralAst::Number(7),
                        data_type: ColumnType::Int64,
                    },
                },
                InsertValue {
                    column: column(2, ColumnType::Text, true),
                    value: LogicalExpression::Literal {
                        value: LiteralAst::String(b"Alice".to_vec()),
                        data_type: ColumnType::Text,
                    },
                },
                InsertValue {
                    column: column(3, ColumnType::Bool, false),
                    value: LogicalExpression::Literal {
                        value: LiteralAst::Boolean(true),
                        data_type: ColumnType::Bool,
                    },
                },
            ],
        }
    );
}

#[test]
fn plans_projection_over_filtered_sequential_scan() {
    let catalog = accounts_catalog();
    let plan = plan(
        "SELECT id, name FROM accounts WHERE enabled = TRUE;",
        &catalog,
    );

    assert_eq!(
        plan,
        LogicalPlan::Projection {
            input: Box::new(LogicalPlan::Filter {
                input: Box::new(LogicalPlan::SeqScan {
                    table_id: TableId::new(10),
                }),
                predicate: LogicalExpression::Equals {
                    left: Box::new(LogicalExpression::Column(column(
                        3,
                        ColumnType::Bool,
                        false,
                    ))),
                    right: Box::new(LogicalExpression::Literal {
                        value: LiteralAst::Boolean(true),
                        data_type: ColumnType::Bool,
                    }),
                },
            }),
            expressions: vec![
                LogicalExpression::Column(column(1, ColumnType::Int64, false)),
                LogicalExpression::Column(column(2, ColumnType::Text, true)),
            ],
        }
    );
}

#[test]
fn plans_projection_over_unfiltered_sequential_scan() {
    let catalog = accounts_catalog();
    let plan = plan("SELECT name FROM accounts;", &catalog);

    assert_eq!(
        plan,
        LogicalPlan::Projection {
            input: Box::new(LogicalPlan::SeqScan {
                table_id: TableId::new(10),
            }),
            expressions: vec![LogicalExpression::Column(
                column(2, ColumnType::Text, true,)
            )],
        }
    );
}

#[test]
fn plans_delete_by_typed_filter() {
    let catalog = accounts_catalog();
    let plan = plan("DELETE FROM accounts WHERE id = 7;", &catalog);

    assert_eq!(
        plan,
        LogicalPlan::DeleteByFilter {
            table_id: TableId::new(10),
            predicate: LogicalExpression::Equals {
                left: Box::new(LogicalExpression::Column(column(
                    1,
                    ColumnType::Int64,
                    false,
                ))),
                right: Box::new(LogicalExpression::Literal {
                    value: LiteralAst::Number(7),
                    data_type: ColumnType::Int64,
                }),
            },
        }
    );
}
