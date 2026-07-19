use crate::catalog::{Catalog, ColumnSchema, TableSchema};
use crate::cli::binder::{
    BinderError, BinderResult, BoundColumnRef, BoundDeleteFromStatement, BoundInsertIntoStatement,
    BoundPredicate, BoundSelectFromStatement, BoundStatement, BoundTableRef,
};
use crate::cli::parser::{
    DeleteFromStatement, InsertIntoStatement, PredicateAst, SelectFromStatement, Statement,
};

#[derive(Debug, Clone, Copy)]
pub struct Binder<'catalog> {
    catalog: &'catalog Catalog,
}

impl<'catalog> Binder<'catalog> {
    pub const fn new(catalog: &'catalog Catalog) -> Self {
        Self { catalog }
    }

    pub fn bind(&self, statement: Statement) -> BinderResult<BoundStatement> {
        match statement {
            Statement::CreateTable(statement) => Ok(BoundStatement::CreateTable(statement)),
            Statement::Insert(statement) => Ok(BoundStatement::Insert(statement)),
            Statement::InsertInto(statement) => self.bind_insert_into(statement),
            Statement::Select(statement) => Ok(BoundStatement::Select(statement)),
            Statement::SelectFrom(statement) => self.bind_select_from(statement),
            Statement::Delete(statement) => Ok(BoundStatement::Delete(statement)),
            Statement::DeleteFrom(statement) => self.bind_delete_from(statement),
        }
    }

    fn bind_insert_into(&self, statement: InsertIntoStatement) -> BinderResult<BoundStatement> {
        let table = self.bind_table(&statement.table_name)?;
        let columns = statement
            .columns
            .iter()
            .map(|column_name| self.bind_column(&table.schema, column_name))
            .collect::<BinderResult<_>>()?;

        Ok(BoundStatement::InsertInto(BoundInsertIntoStatement {
            table,
            columns,
            values: statement.values,
        }))
    }

    fn bind_select_from(&self, statement: SelectFromStatement) -> BinderResult<BoundStatement> {
        let table = self.bind_table(&statement.table_name)?;
        let projections = statement
            .projections
            .iter()
            .map(|projection| self.bind_column(&table.schema, &projection.column_name))
            .collect::<BinderResult<_>>()?;
        let predicate = statement
            .predicate
            .map(|predicate| self.bind_predicate(&table.schema, predicate))
            .transpose()?;

        Ok(BoundStatement::SelectFrom(BoundSelectFromStatement {
            table,
            projections,
            predicate,
        }))
    }

    fn bind_delete_from(&self, statement: DeleteFromStatement) -> BinderResult<BoundStatement> {
        let table = self.bind_table(&statement.table_name)?;
        let predicate = self.bind_predicate(&table.schema, statement.predicate)?;

        Ok(BoundStatement::DeleteFrom(BoundDeleteFromStatement {
            table,
            predicate,
        }))
    }

    fn bind_table(&self, table_name: &str) -> BinderResult<BoundTableRef> {
        let schema =
            self.catalog
                .table_by_name(table_name)
                .ok_or_else(|| BinderError::UnknownTable {
                    table_name: table_name.to_owned(),
                })?;

        Ok(BoundTableRef {
            table_id: schema.table_id(),
            schema: schema.clone(),
        })
    }

    fn bind_column(&self, table: &TableSchema, column_name: &str) -> BinderResult<BoundColumnRef> {
        let column =
            table
                .column_by_name(column_name)
                .ok_or_else(|| BinderError::UnknownColumn {
                    table_name: table.table_name().to_owned(),
                    column_name: column_name.to_owned(),
                })?;

        Ok(to_bound_column(table, column))
    }

    fn bind_predicate(
        &self,
        table: &TableSchema,
        predicate: PredicateAst,
    ) -> BinderResult<BoundPredicate> {
        Ok(BoundPredicate {
            column: self.bind_column(table, &predicate.column_name)?,
            literal: predicate.literal,
        })
    }
}

fn to_bound_column(table: &TableSchema, column: &ColumnSchema) -> BoundColumnRef {
    BoundColumnRef {
        table_id: table.table_id(),
        column_id: column.column_id(),
        data_type: column.data_type(),
        nullable: column.nullable(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ColumnType, TableId};
    use crate::cli::binder::BinderError;
    use crate::cli::parser::{
        DeleteFromStatement, InsertIntoStatement, LiteralAst, PredicateAst, ProjectionAst,
        SelectFromStatement,
    };

    fn test_catalog() -> Catalog {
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
    fn binds_select_table_projection_and_predicate() {
        let catalog = test_catalog();
        let binder = Binder::new(&catalog);

        let bound = binder
            .bind(Statement::SelectFrom(SelectFromStatement {
                table_name: "accounts".to_owned(),
                projections: vec![
                    ProjectionAst {
                        column_name: "id".to_owned(),
                    },
                    ProjectionAst {
                        column_name: "name".to_owned(),
                    },
                ],
                predicate: Some(PredicateAst {
                    column_name: "enabled".to_owned(),
                    literal: LiteralAst::Boolean(true),
                }),
            }))
            .unwrap();

        let BoundStatement::SelectFrom(bound) = bound else {
            panic!("expected bound select from statement");
        };
        assert_eq!(bound.table.table_id, TableId::new(10));
        assert_eq!(bound.table.schema.table_name(), "accounts");
        assert_eq!(
            bound.projections,
            vec![
                BoundColumnRef {
                    table_id: TableId::new(10),
                    column_id: 1,
                    data_type: ColumnType::Int64,
                    nullable: false,
                },
                BoundColumnRef {
                    table_id: TableId::new(10),
                    column_id: 2,
                    data_type: ColumnType::Text,
                    nullable: true,
                },
            ]
        );
        assert_eq!(
            bound.predicate,
            Some(BoundPredicate {
                column: BoundColumnRef {
                    table_id: TableId::new(10),
                    column_id: 3,
                    data_type: ColumnType::Bool,
                    nullable: false,
                },
                literal: LiteralAst::Boolean(true),
            })
        );
    }

    #[test]
    fn binds_insert_and_delete_columns() {
        let catalog = test_catalog();
        let binder = Binder::new(&catalog);

        let insert = binder
            .bind(Statement::InsertInto(InsertIntoStatement {
                table_name: "accounts".to_owned(),
                columns: vec!["name".to_owned(), "id".to_owned()],
                values: vec![LiteralAst::String(b"Alice".to_vec()), LiteralAst::Number(7)],
            }))
            .unwrap();
        let BoundStatement::InsertInto(insert) = insert else {
            panic!("expected bound insert into statement");
        };
        assert_eq!(insert.table.table_id, TableId::new(10));
        assert_eq!(
            insert
                .columns
                .iter()
                .map(|column| column.column_id)
                .collect::<Vec<_>>(),
            vec![2, 1]
        );
        assert_eq!(
            insert.values,
            vec![LiteralAst::String(b"Alice".to_vec()), LiteralAst::Number(7)]
        );

        let delete = binder
            .bind(Statement::DeleteFrom(DeleteFromStatement {
                table_name: "accounts".to_owned(),
                predicate: PredicateAst {
                    column_name: "enabled".to_owned(),
                    literal: LiteralAst::Boolean(false),
                },
            }))
            .unwrap();
        let BoundStatement::DeleteFrom(delete) = delete else {
            panic!("expected bound delete from statement");
        };
        assert_eq!(delete.table.table_id, TableId::new(10));
        assert_eq!(delete.predicate.column.column_id, 3);
        assert_eq!(delete.predicate.literal, LiteralAst::Boolean(false));
    }

    #[test]
    fn rejects_unknown_table() {
        let catalog = test_catalog();
        let binder = Binder::new(&catalog);

        let result = binder.bind(Statement::SelectFrom(SelectFromStatement {
            table_name: "missing".to_owned(),
            projections: vec![ProjectionAst {
                column_name: "id".to_owned(),
            }],
            predicate: None,
        }));

        assert_eq!(
            result,
            Err(BinderError::UnknownTable {
                table_name: "missing".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_unknown_column() {
        let catalog = test_catalog();
        let binder = Binder::new(&catalog);

        let result = binder.bind(Statement::SelectFrom(SelectFromStatement {
            table_name: "accounts".to_owned(),
            projections: vec![ProjectionAst {
                column_name: "missing".to_owned(),
            }],
            predicate: None,
        }));

        assert_eq!(
            result,
            Err(BinderError::UnknownColumn {
                table_name: "accounts".to_owned(),
                column_name: "missing".to_owned(),
            })
        );
    }
}
