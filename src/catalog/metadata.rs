use std::collections::HashSet;

use crate::catalog::{CatalogError, CatalogResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TableId(u64);

impl TableId {
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl From<u64> for TableId {
    fn from(value: u64) -> Self {
        Self::new(value)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSchema {
    column_id: u64,
    name: String,
    data_type: String,
    nullable: bool,
    default_expr: Option<String>,
}

impl ColumnSchema {
    pub fn new(
        column_id: u64,
        name: impl Into<String>,
        data_type: impl Into<String>,
        nullable: bool,
        default_expr: Option<String>,
    ) -> Self {
        Self {
            column_id,
            name: name.into(),
            data_type: data_type.into(),
            nullable,
            default_expr,
        }
    }

    pub const fn column_id(&self) -> u64 {
        self.column_id
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn data_type(&self) -> &str {
        &self.data_type
    }

    pub const fn nullable(&self) -> bool {
        self.nullable
    }

    pub fn default_expr(&self) -> Option<&str> {
        self.default_expr.as_deref()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableSchema {
    table_id: TableId,
    table_name: String,
    columns: Vec<ColumnSchema>,
}

impl TableSchema {
    pub fn new(
        table_id: impl Into<TableId>,
        table_name: impl Into<String>,
        columns: Vec<ColumnSchema>,
    ) -> CatalogResult<Self> {
        let table_name = table_name.into();
        Self::validate_columns(&table_name, &columns)?;

        Ok(Self {
            table_id: table_id.into(),
            table_name,
            columns,
        })
    }

    fn validate_columns(table_name: &str, columns: &[ColumnSchema]) -> CatalogResult<()> {
        if columns.is_empty() {
            return Err(CatalogError::EmptyColumns {
                table_name: table_name.to_owned(),
            });
        }

        let mut column_names = HashSet::with_capacity(columns.len());
        for column in columns {
            if !column_names.insert(column.name()) {
                return Err(CatalogError::DuplicateColumnName {
                    table_name: table_name.to_owned(),
                    column_name: column.name().to_owned(),
                });
            }
        }

        Ok(())
    }

    pub const fn table_id(&self) -> TableId {
        self.table_id
    }

    pub fn table_name(&self) -> &str {
        &self.table_name
    }

    pub fn columns(&self) -> &[ColumnSchema] {
        &self.columns
    }

    pub fn column_by_name(&self, column_name: &str) -> Option<&ColumnSchema> {
        self.columns
            .iter()
            .find(|column| column.name() == column_name)
    }

    pub fn column_by_id(&self, column_id: u64) -> Option<&ColumnSchema> {
        self.columns
            .iter()
            .find(|column| column.column_id() == column_id)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    tables: Vec<TableSchema>,
}

impl Catalog {
    pub const fn new() -> Self {
        Self { tables: Vec::new() }
    }

    pub fn from_tables(tables: impl IntoIterator<Item = TableSchema>) -> CatalogResult<Self> {
        let mut catalog = Self::new();
        for table in tables {
            catalog.register_table(table)?;
        }
        Ok(catalog)
    }

    pub fn register_table(&mut self, table: TableSchema) -> CatalogResult<()> {
        if self.table_by_name(table.table_name()).is_some() {
            return Err(CatalogError::DuplicateTableName {
                table_name: table.table_name().to_owned(),
            });
        }

        self.tables.push(table);
        Ok(())
    }

    pub fn tables(&self) -> &[TableSchema] {
        &self.tables
    }

    pub fn table_by_name(&self, table_name: &str) -> Option<&TableSchema> {
        self.tables
            .iter()
            .find(|table| table.table_name() == table_name)
    }

    pub fn table_by_id(&self, table_id: TableId) -> Option<&TableSchema> {
        self.tables
            .iter()
            .find(|table| table.table_id() == table_id)
    }
}
