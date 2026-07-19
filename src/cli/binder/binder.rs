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
