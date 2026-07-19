use std::collections::HashSet;

use crate::catalog::{ColumnSchema, ColumnType, TableId};
use crate::cli::binder::{
    BoundColumnRef, BoundInsertIntoStatement, BoundPredicate, BoundStatement, BoundTableRef,
};
use crate::cli::parser::{LiteralAst, parse_literal};
use crate::cli::planner::{PlannerError, PlannerResult};

#[derive(Debug, Clone, Copy, Default)]
pub struct TypeChecker;

impl TypeChecker {
    pub const fn new() -> Self {
        Self
    }

    pub fn check(&self, statement: BoundStatement) -> PlannerResult<BoundStatement> {
        match statement {
            BoundStatement::InsertInto(statement) => self
                .check_insert_into(statement)
                .map(BoundStatement::InsertInto),
            BoundStatement::SelectFrom(statement) => {
                if let Some(predicate) = &statement.predicate {
                    self.check_predicate(&statement.table, predicate)?;
                }
                Ok(BoundStatement::SelectFrom(statement))
            }
            BoundStatement::DeleteFrom(statement) => {
                self.check_predicate(&statement.table, &statement.predicate)?;
                Ok(BoundStatement::DeleteFrom(statement))
            }
            other => Ok(other),
        }
    }

    fn check_insert_into(
        &self,
        statement: BoundInsertIntoStatement,
    ) -> PlannerResult<BoundInsertIntoStatement> {
        let BoundInsertIntoStatement {
            table,
            columns,
            values,
        } = statement;
        let target_columns = if columns.is_empty() {
            table
                .schema
                .columns()
                .iter()
                .map(|column| to_bound_column(table.table_id, column))
                .collect::<Vec<_>>()
        } else {
            columns
        };

        self.check_value_count(&table, &target_columns, values.len())?;

        let mut value_by_column = target_columns
            .iter()
            .map(|column| column.column_id)
            .zip(values)
            .collect::<Vec<_>>();
        let mut normalized_columns = Vec::with_capacity(table.schema.columns().len());
        let mut normalized_values = Vec::with_capacity(table.schema.columns().len());

        for column in table.schema.columns() {
            let value = match value_by_column
                .iter()
                .position(|(column_id, _)| *column_id == column.column_id())
            {
                Some(position) => value_by_column.swap_remove(position).1,
                None => self.default_value(&table, column)?,
            };

            self.check_insert_value(&table, column, &value)?;
            normalized_columns.push(to_bound_column(table.table_id, column));
            normalized_values.push(value);
        }

        Ok(BoundInsertIntoStatement {
            table,
            columns: normalized_columns,
            values: normalized_values,
        })
    }

    fn check_value_count(
        &self,
        table: &BoundTableRef,
        columns: &[BoundColumnRef],
        actual: usize,
    ) -> PlannerResult<()> {
        let mut column_ids = HashSet::with_capacity(columns.len());
        let unique_columns = columns
            .iter()
            .filter(|column| column_ids.insert(column.column_id))
            .copied()
            .collect::<Vec<_>>();
        let expected = unique_columns.len();

        if expected == actual && expected == columns.len() {
            return Ok(());
        }

        Err(PlannerError::ValueCountMismatch {
            table_name: table.schema.table_name().to_owned(),
            column_names: unique_columns
                .iter()
                .map(|column| self.column_schema(table, column).name().to_owned())
                .collect(),
            expected,
            actual,
        })
    }

    fn default_value(
        &self,
        table: &BoundTableRef,
        column: &ColumnSchema,
    ) -> PlannerResult<LiteralAst> {
        let Some(default_expression) = column.default_expr() else {
            if column.nullable() {
                return Ok(LiteralAst::Null);
            }

            return Err(PlannerError::NotNullViolation {
                table_name: table.schema.table_name().to_owned(),
                column_name: column.name().to_owned(),
            });
        };

        parse_literal(default_expression).map_err(|_| PlannerError::InvalidDefault {
            table_name: table.schema.table_name().to_owned(),
            column_name: column.name().to_owned(),
            default_expression: default_expression.to_owned(),
        })
    }

    fn check_insert_value(
        &self,
        table: &BoundTableRef,
        column: &ColumnSchema,
        literal: &LiteralAst,
    ) -> PlannerResult<()> {
        if literal == &LiteralAst::Null {
            return if column.nullable() {
                Ok(())
            } else {
                Err(PlannerError::NotNullViolation {
                    table_name: table.schema.table_name().to_owned(),
                    column_name: column.name().to_owned(),
                })
            };
        }

        self.check_literal_type(table, column, literal)
    }

    fn check_predicate(
        &self,
        table: &BoundTableRef,
        predicate: &BoundPredicate,
    ) -> PlannerResult<()> {
        if predicate.literal == LiteralAst::Null {
            return Ok(());
        }

        let column = self.column_schema(table, &predicate.column);
        self.check_literal_type(table, column, &predicate.literal)
    }

    fn check_literal_type(
        &self,
        table: &BoundTableRef,
        column: &ColumnSchema,
        literal: &LiteralAst,
    ) -> PlannerResult<()> {
        let actual = literal_type(literal).expect("NULL literals must be handled separately");
        let expected = column.data_type();

        if actual == expected {
            return Ok(());
        }

        Err(PlannerError::TypeMismatch {
            table_name: table.schema.table_name().to_owned(),
            column_name: column.name().to_owned(),
            expected,
            actual,
        })
    }

    fn column_schema<'table>(
        &self,
        table: &'table BoundTableRef,
        column: &BoundColumnRef,
    ) -> &'table ColumnSchema {
        table
            .schema
            .column_by_id(column.column_id)
            .expect("bound column must belong to the bound table")
    }
}

fn to_bound_column(table_id: TableId, column: &ColumnSchema) -> BoundColumnRef {
    BoundColumnRef {
        table_id,
        column_id: column.column_id(),
        data_type: column.data_type(),
        nullable: column.nullable(),
    }
}

const fn literal_type(literal: &LiteralAst) -> Option<ColumnType> {
    match literal {
        LiteralAst::Number(_) => Some(ColumnType::Int64),
        LiteralAst::String(_) => Some(ColumnType::Text),
        LiteralAst::Boolean(_) => Some(ColumnType::Bool),
        LiteralAst::Null => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TableSchema;
    use crate::cli::binder::{BoundDeleteFromStatement, BoundSelectFromStatement, BoundStatement};

    fn test_table() -> BoundTableRef {
        let schema = TableSchema::new(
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
                ColumnSchema::new(4, "payload", ColumnType::Bytes, true, None),
            ],
        )
        .unwrap();

        BoundTableRef {
            table_id: schema.table_id(),
            schema,
        }
    }

    fn bound_column(table: &BoundTableRef, column_name: &str) -> BoundColumnRef {
        to_bound_column(
            table.table_id,
            table.schema.column_by_name(column_name).unwrap(),
        )
    }

    fn insert_statement(column_names: &[&str], values: Vec<LiteralAst>) -> BoundStatement {
        let table = test_table();
        let columns = column_names
            .iter()
            .map(|column_name| bound_column(&table, column_name))
            .collect();

        BoundStatement::InsertInto(BoundInsertIntoStatement {
            table,
            columns,
            values,
        })
    }

    #[test]
    fn completes_omitted_columns_and_orders_values_by_schema() {
        let statement = insert_statement(
            &["enabled", "id"],
            vec![LiteralAst::Boolean(false), LiteralAst::Number(7)],
        );

        let checked = TypeChecker::new().check(statement).unwrap();

        let BoundStatement::InsertInto(checked) = checked else {
            panic!("expected checked insert into statement");
        };
        assert_eq!(
            checked
                .columns
                .iter()
                .map(|column| column.column_id)
                .collect::<Vec<_>>(),
            vec![1, 2, 3, 4]
        );
        assert_eq!(
            checked.values,
            vec![
                LiteralAst::Number(7),
                LiteralAst::String(b"anonymous".to_vec()),
                LiteralAst::Boolean(false),
                LiteralAst::Null,
            ]
        );
    }

    #[test]
    fn treats_an_empty_column_list_as_all_table_columns() {
        let statement = insert_statement(
            &[],
            vec![
                LiteralAst::Number(7),
                LiteralAst::String(b"Alice".to_vec()),
                LiteralAst::Boolean(true),
                LiteralAst::Null,
            ],
        );

        let checked = TypeChecker::new().check(statement).unwrap();

        let BoundStatement::InsertInto(checked) = checked else {
            panic!("expected checked insert into statement");
        };
        assert_eq!(checked.columns.len(), 4);
        assert_eq!(checked.values.len(), 4);
    }

    #[test]
    fn rejects_value_count_mismatch() {
        let statement = insert_statement(&["id", "name"], vec![LiteralAst::Number(7)]);

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::ValueCountMismatch {
                table_name: "accounts".to_owned(),
                column_names: vec!["id".to_owned(), "name".to_owned()],
                expected: 2,
                actual: 1,
            })
        );
    }

    #[test]
    fn rejects_duplicate_target_columns_as_a_count_mismatch() {
        let statement = insert_statement(
            &["id", "id"],
            vec![LiteralAst::Number(7), LiteralAst::Number(8)],
        );

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::ValueCountMismatch {
                table_name: "accounts".to_owned(),
                column_names: vec!["id".to_owned()],
                expected: 1,
                actual: 2,
            })
        );
    }

    #[test]
    fn rejects_an_omitted_not_null_column_without_a_default() {
        let statement = insert_statement(&["name"], vec![LiteralAst::String(b"Alice".to_vec())]);

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::NotNullViolation {
                table_name: "accounts".to_owned(),
                column_name: "id".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_null_for_a_not_null_column() {
        let statement = insert_statement(&["id"], vec![LiteralAst::Null]);

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::NotNullViolation {
                table_name: "accounts".to_owned(),
                column_name: "id".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_an_insert_literal_with_the_wrong_type() {
        let statement = insert_statement(&["id"], vec![LiteralAst::String(b"7".to_vec())]);

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::TypeMismatch {
                table_name: "accounts".to_owned(),
                column_name: "id".to_owned(),
                expected: ColumnType::Int64,
                actual: ColumnType::Text,
            })
        );
    }

    #[test]
    fn rejects_an_invalid_catalog_default_expression() {
        let schema = TableSchema::new(
            20,
            "events",
            vec![
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(
                    2,
                    "enabled",
                    ColumnType::Bool,
                    true,
                    Some("NOT A LITERAL".to_owned()),
                ),
            ],
        )
        .unwrap();
        let table = BoundTableRef {
            table_id: schema.table_id(),
            schema,
        };
        let id = bound_column(&table, "id");
        let statement = BoundStatement::InsertInto(BoundInsertIntoStatement {
            table,
            columns: vec![id],
            values: vec![LiteralAst::Number(1)],
        });

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::InvalidDefault {
                table_name: "events".to_owned(),
                column_name: "enabled".to_owned(),
                default_expression: "NOT A LITERAL".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_a_catalog_default_with_the_wrong_type() {
        let schema = TableSchema::new(
            20,
            "events",
            vec![
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(
                    2,
                    "enabled",
                    ColumnType::Bool,
                    true,
                    Some("'true'".to_owned()),
                ),
            ],
        )
        .unwrap();
        let table = BoundTableRef {
            table_id: schema.table_id(),
            schema,
        };
        let id = bound_column(&table, "id");
        let statement = BoundStatement::InsertInto(BoundInsertIntoStatement {
            table,
            columns: vec![id],
            values: vec![LiteralAst::Number(1)],
        });

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::TypeMismatch {
                table_name: "events".to_owned(),
                column_name: "enabled".to_owned(),
                expected: ColumnType::Bool,
                actual: ColumnType::Text,
            })
        );
    }

    #[test]
    fn rejects_a_select_predicate_literal_with_the_wrong_type() {
        let table = test_table();
        let id = bound_column(&table, "id");
        let statement = BoundStatement::SelectFrom(BoundSelectFromStatement {
            table,
            projections: vec![id],
            predicate: Some(BoundPredicate {
                column: id,
                literal: LiteralAst::Boolean(true),
            }),
        });

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::TypeMismatch {
                table_name: "accounts".to_owned(),
                column_name: "id".to_owned(),
                expected: ColumnType::Int64,
                actual: ColumnType::Bool,
            })
        );
    }

    #[test]
    fn rejects_a_delete_predicate_literal_with_the_wrong_type() {
        let table = test_table();
        let enabled = bound_column(&table, "enabled");
        let statement = BoundStatement::DeleteFrom(BoundDeleteFromStatement {
            table,
            predicate: BoundPredicate {
                column: enabled,
                literal: LiteralAst::Number(1),
            },
        });

        let result = TypeChecker::new().check(statement);

        assert_eq!(
            result,
            Err(PlannerError::TypeMismatch {
                table_name: "accounts".to_owned(),
                column_name: "enabled".to_owned(),
                expected: ColumnType::Bool,
                actual: ColumnType::Int64,
            })
        );
    }
}
