use std::collections::HashSet;

use crate::catalog::{CatalogError, CatalogResult, ColumnType};
use crate::disk::PageId;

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
pub struct TableStorageDescriptor {
    table_id: TableId,
    root_page_id: PageId,
    page_ids: Vec<PageId>,
}

impl TableStorageDescriptor {
    pub fn new(table_id: impl Into<TableId>, root_page_id: PageId) -> Self {
        Self {
            table_id: table_id.into(),
            root_page_id,
            page_ids: vec![root_page_id],
        }
    }

    pub const fn table_id(&self) -> TableId {
        self.table_id
    }

    pub const fn root_page_id(&self) -> PageId {
        self.root_page_id
    }

    pub fn page_ids(&self) -> &[PageId] {
        &self.page_ids
    }

    /// Adds an allocated page to this table.
    ///
    /// Returns `true` when the page was newly registered and `false` when the
    /// descriptor already contained it.
    pub fn add_page(&mut self, page_id: PageId) -> bool {
        if self.page_ids.contains(&page_id) {
            return false;
        }

        self.page_ids.push(page_id);
        true
    }

    pub fn contains_page(&self, page_id: PageId) -> bool {
        self.page_ids.contains(&page_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColumnSchema {
    column_id: u64,
    name: String,
    data_type: ColumnType,
    nullable: bool,
    default_expr: Option<String>,
}

impl ColumnSchema {
    pub fn new(
        column_id: u64,
        name: impl Into<String>,
        data_type: ColumnType,
        nullable: bool,
        default_expr: Option<String>,
    ) -> Self {
        Self {
            column_id,
            name: name.into(),
            data_type,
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

    pub const fn data_type(&self) -> ColumnType {
        self.data_type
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

#[cfg(test)]
mod tests {
    use super::*;

    fn column(column_id: u64, name: &str) -> ColumnSchema {
        ColumnSchema::new(column_id, name, ColumnType::Int64, false, None)
    }

    fn table(table_id: u64, table_name: &str) -> TableSchema {
        TableSchema::new(table_id, table_name, vec![column(1, "id")]).unwrap()
    }

    #[test]
    fn creates_column_schema() {
        let column = ColumnSchema::new(
            1,
            "display_name",
            ColumnType::Text,
            true,
            Some("'anonymous'".to_owned()),
        );

        assert_eq!(column.column_id(), 1);
        assert_eq!(column.name(), "display_name");
        assert_eq!(column.data_type(), ColumnType::Text);
        assert!(column.nullable());
        assert_eq!(column.default_expr(), Some("'anonymous'"));
    }

    #[test]
    fn creates_table_storage_descriptor_with_root_page() {
        let descriptor = TableStorageDescriptor::new(TableId::new(10), 42);

        assert_eq!(descriptor.table_id(), TableId::new(10));
        assert_eq!(descriptor.root_page_id(), 42);
        assert_eq!(descriptor.page_ids(), &[42]);
        assert!(descriptor.contains_page(42));
    }

    #[test]
    fn adds_each_table_page_once() {
        let mut descriptor = TableStorageDescriptor::new(10, 42);

        assert!(descriptor.add_page(43));
        assert!(!descriptor.add_page(43));
        assert!(!descriptor.add_page(42));

        assert_eq!(descriptor.page_ids(), &[42, 43]);
    }

    #[test]
    fn creates_table_schema_with_columns() {
        let schema = TableSchema::new(
            TableId::new(10),
            "users",
            vec![column(1, "id"), column(2, "name")],
        )
        .unwrap();

        assert_eq!(schema.table_id(), TableId::new(10));
        assert_eq!(schema.table_id().value(), 10);
        assert_eq!(schema.table_name(), "users");
        assert_eq!(schema.columns().len(), 2);
        assert_eq!(schema.column_by_name("name").unwrap().column_id(), 2);
        assert_eq!(schema.column_by_id(1).unwrap().name(), "id");
        assert!(schema.column_by_name("unknown").is_none());
        assert!(schema.column_by_id(99).is_none());
    }

    #[test]
    fn rejects_table_without_columns() {
        let result = TableSchema::new(1, "users", vec![]);

        assert_eq!(
            result,
            Err(CatalogError::EmptyColumns {
                table_name: "users".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_duplicate_column_names_in_same_table() {
        let result = TableSchema::new(1, "users", vec![column(1, "email"), column(2, "email")]);

        assert_eq!(
            result,
            Err(CatalogError::DuplicateColumnName {
                table_name: "users".to_owned(),
                column_name: "email".to_owned(),
            })
        );
    }

    #[test]
    fn allows_same_column_name_in_different_tables() {
        let users = table(1, "users");
        let orders = table(2, "orders");

        let catalog = Catalog::from_tables([users, orders]).unwrap();

        assert_eq!(catalog.tables().len(), 2);
        assert_eq!(
            catalog.table_by_id(TableId::new(2)).unwrap().table_name(),
            "orders"
        );
        assert_eq!(
            catalog.table_by_name("users").unwrap().table_id().value(),
            1
        );
    }

    #[test]
    fn rejects_duplicate_table_names() {
        let mut catalog = Catalog::new();
        catalog.register_table(table(1, "users")).unwrap();

        let result = catalog.register_table(table(2, "users"));

        assert_eq!(
            result,
            Err(CatalogError::DuplicateTableName {
                table_name: "users".to_owned(),
            })
        );
        assert_eq!(catalog.tables().len(), 1);
        assert_eq!(
            catalog.table_by_name("users").unwrap().table_id().value(),
            1
        );
    }
}
