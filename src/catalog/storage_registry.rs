use crate::catalog::{CatalogRepositoryResult, TableId, TableStorageDescriptor};

/// Persistence boundary for table-specific storage metadata.
pub trait TableStorageRegistry {
    /// Loads every table storage descriptor in insertion order.
    fn load_all_storage_descriptors(&self) -> CatalogRepositoryResult<Vec<TableStorageDescriptor>>;

    /// Inserts a descriptor, or replaces the descriptor for the same table.
    fn save_storage_descriptor(
        &mut self,
        descriptor: &TableStorageDescriptor,
    ) -> CatalogRepositoryResult<()>;

    /// Finds a storage descriptor by table identifier.
    fn find_storage_descriptor_by_table_id(
        &self,
        table_id: TableId,
    ) -> CatalogRepositoryResult<Option<TableStorageDescriptor>>;
}
