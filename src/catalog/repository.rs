use crate::catalog::{CatalogRepositoryResult, TableSchema, TableStorageDescriptor};

/// Persistence boundary for table metadata.
pub trait CatalogRepository {
    /// Loads every table schema in insertion order.
    fn load_all_tables(&self) -> CatalogRepositoryResult<Vec<TableSchema>>;

    /// Inserts a table schema, or replaces the schema with the same table name.
    fn save_table(&mut self, table: &TableSchema) -> CatalogRepositoryResult<()>;

    /// Creates a table schema and its initial storage descriptor in one catalog update.
    ///
    /// Unlike [`Self::save_table`], this operation rejects a duplicate table name.
    fn create_table(
        &mut self,
        table: &TableSchema,
        descriptor: &TableStorageDescriptor,
    ) -> CatalogRepositoryResult<()>;

    /// Finds a table schema by its exact name.
    fn find_table_by_name(&self, table_name: &str) -> CatalogRepositoryResult<Option<TableSchema>>;
}
