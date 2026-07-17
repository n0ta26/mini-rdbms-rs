use crate::catalog::{CatalogRepositoryResult, TableSchema};

/// Persistence boundary for table metadata.
pub trait CatalogRepository {
    /// Loads every table schema in insertion order.
    fn load_all_tables(&self) -> CatalogRepositoryResult<Vec<TableSchema>>;

    /// Inserts a table schema, or replaces the schema with the same table name.
    fn save_table(&mut self, table: &TableSchema) -> CatalogRepositoryResult<()>;

    /// Finds a table schema by its exact name.
    fn find_table_by_name(&self, table_name: &str) -> CatalogRepositoryResult<Option<TableSchema>>;
}
