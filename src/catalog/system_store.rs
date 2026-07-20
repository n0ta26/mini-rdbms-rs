use super::serialization::{CatalogSnapshot, deserialize_catalog, serialize_catalog};
use crate::catalog::{
    CatalogError, CatalogRepository, CatalogRepositoryResult, TableId, TableSchema,
    TableStorageDescriptor, TableStorageRegistry,
};
use crate::storage::StorageEngine;

/// Catalog repository backed by a dedicated storage engine.
///
/// The supplied engine owns only system-catalog bytes. Keeping it separate from
/// the engine used for user pages prevents catalog growth from changing user
/// page identifiers or overwriting user records.
pub struct SystemCatalogStore<S>
where
    S: StorageEngine,
{
    storage: S,
}

impl<S> SystemCatalogStore<S>
where
    S: StorageEngine,
{
    /// Opens a system catalog and bootstraps an empty, versioned header when the
    /// underlying storage has not been initialized yet.
    pub fn open(storage: S) -> CatalogRepositoryResult<Self> {
        let store = Self { storage };

        if store.storage.is_empty()? {
            store.write_catalog(&CatalogSnapshot::default())?;
        } else {
            store.read_catalog()?;
        }

        Ok(store)
    }

    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn into_storage(self) -> S {
        self.storage
    }

    fn read_catalog(&self) -> CatalogRepositoryResult<CatalogSnapshot> {
        let storage_len = self.storage.len()?;
        let storage_len = usize::try_from(storage_len).map_err(|_| {
            crate::catalog::CatalogRepositoryError::InvalidFormat {
                message: "system catalog is too large for this platform".to_owned(),
            }
        })?;
        let mut bytes = vec![0; storage_len];
        self.storage.read_exact_at(0, &mut bytes)?;
        deserialize_catalog(&bytes)
    }

    fn write_catalog(&self, catalog: &CatalogSnapshot) -> CatalogRepositoryResult<()> {
        let bytes = serialize_catalog(catalog)?;
        self.storage.write_exact_at(0, &bytes)?;
        self.storage.truncate(bytes.len() as u64)?;
        self.storage.sync()?;
        Ok(())
    }
}

impl<S> CatalogRepository for SystemCatalogStore<S>
where
    S: StorageEngine,
{
    fn load_all_tables(&self) -> CatalogRepositoryResult<Vec<TableSchema>> {
        Ok(self.read_catalog()?.tables)
    }

    fn save_table(&mut self, table: &TableSchema) -> CatalogRepositoryResult<()> {
        let mut catalog = self.read_catalog()?;

        if let Some(existing) = catalog
            .tables
            .iter_mut()
            .find(|existing| existing.table_name() == table.table_name())
        {
            *existing = table.clone();
        } else {
            catalog.tables.push(table.clone());
        }

        self.write_catalog(&catalog)
    }

    fn create_table(
        &mut self,
        table: &TableSchema,
        descriptor: &TableStorageDescriptor,
    ) -> CatalogRepositoryResult<()> {
        let mut catalog = self.read_catalog()?;

        if catalog
            .tables
            .iter()
            .any(|existing| existing.table_name() == table.table_name())
        {
            return Err(CatalogError::DuplicateTableName {
                table_name: table.table_name().to_owned(),
            }
            .into());
        }

        catalog.tables.push(table.clone());
        catalog.storage_descriptors.push(descriptor.clone());
        self.write_catalog(&catalog)
    }

    fn find_table_by_name(&self, table_name: &str) -> CatalogRepositoryResult<Option<TableSchema>> {
        Ok(self
            .read_catalog()?
            .tables
            .into_iter()
            .find(|table| table.table_name() == table_name))
    }
}

impl<S> TableStorageRegistry for SystemCatalogStore<S>
where
    S: StorageEngine,
{
    fn load_all_storage_descriptors(&self) -> CatalogRepositoryResult<Vec<TableStorageDescriptor>> {
        Ok(self.read_catalog()?.storage_descriptors)
    }

    fn save_storage_descriptor(
        &mut self,
        descriptor: &TableStorageDescriptor,
    ) -> CatalogRepositoryResult<()> {
        let mut catalog = self.read_catalog()?;

        if let Some(existing) = catalog
            .storage_descriptors
            .iter_mut()
            .find(|existing| existing.table_id() == descriptor.table_id())
        {
            *existing = descriptor.clone();
        } else {
            catalog.storage_descriptors.push(descriptor.clone());
        }

        self.write_catalog(&catalog)
    }

    fn find_storage_descriptor_by_table_id(
        &self,
        table_id: TableId,
    ) -> CatalogRepositoryResult<Option<TableStorageDescriptor>> {
        Ok(self
            .read_catalog()?
            .storage_descriptors
            .into_iter()
            .find(|descriptor| descriptor.table_id() == table_id))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::{ColumnSchema, ColumnType};
    use crate::storage::{FileStorage, StorageEngine};
    use crate::util::TestFile;

    fn table(table_id: u64, name: &str, column_name: &str) -> TableSchema {
        TableSchema::new(
            table_id,
            name,
            vec![ColumnSchema::new(
                1,
                column_name,
                ColumnType::Int64,
                false,
                None,
            )],
        )
        .expect("schema should be valid")
    }

    fn descriptor(table_id: u64, root_page_id: u64, page_ids: &[u64]) -> TableStorageDescriptor {
        let mut descriptor = TableStorageDescriptor::new(table_id, root_page_id);
        for page_id in page_ids {
            descriptor.add_page(*page_id);
        }
        descriptor
    }

    #[test]
    fn bootstraps_empty_storage_with_a_versioned_catalog() {
        let test_file = TestFile::new("bootstraps_empty_system_catalog");
        let storage = FileStorage::open(test_file.path()).expect("failed to open storage");

        let store = SystemCatalogStore::open(storage).expect("failed to open system catalog");

        assert!(
            store
                .load_all_tables()
                .expect("failed to load catalog")
                .is_empty()
        );
        assert!(store.storage().len().expect("failed to get length") > 0);
    }

    #[test]
    fn saves_finds_and_replaces_table_by_name() {
        let test_file = TestFile::new("upserts_system_catalog_table");
        let storage = FileStorage::open(test_file.path()).expect("failed to open storage");
        let mut store = SystemCatalogStore::open(storage).expect("failed to open system catalog");

        store
            .save_table(&table(1, "users", "id"))
            .expect("failed to save table");
        store
            .save_table(&table(2, "orders", "order_id"))
            .expect("failed to save second table");
        store
            .save_table(&table(3, "users", "user_id"))
            .expect("failed to replace table");

        let tables = store.load_all_tables().expect("failed to load all tables");
        let users = store
            .find_table_by_name("users")
            .expect("failed to find users")
            .expect("users should exist");

        assert_eq!(tables.len(), 2);
        assert_eq!(users.table_id().value(), 3);
        assert_eq!(users.columns()[0].name(), "user_id");
        assert_eq!(
            store
                .find_table_by_name("missing")
                .expect("failed to search missing table"),
            None
        );
    }

    #[test]
    fn creates_schema_and_descriptor_together_and_rejects_duplicate_name() {
        let test_file = TestFile::new("creates_table_catalog_entries_together");
        let storage = FileStorage::open(test_file.path()).expect("failed to open storage");
        let mut store = SystemCatalogStore::open(storage).expect("failed to open system catalog");
        let users = table(1, "users", "id");
        let users_descriptor = descriptor(1, 10, &[]);

        store
            .create_table(&users, &users_descriptor)
            .expect("failed to create table metadata");

        assert_eq!(
            store.load_all_tables().expect("failed to load tables"),
            vec![users.clone()]
        );
        assert_eq!(
            store
                .load_all_storage_descriptors()
                .expect("failed to load descriptors"),
            vec![users_descriptor]
        );

        let duplicate = store.create_table(&table(2, "users", "user_id"), &descriptor(2, 20, &[]));

        assert!(matches!(
            duplicate,
            Err(crate::catalog::CatalogRepositoryError::InvalidSchema(
                CatalogError::DuplicateTableName { table_name }
            )) if table_name == "users"
        ));
        assert_eq!(
            store.load_all_tables().expect("failed to reload tables"),
            vec![users]
        );
        assert_eq!(
            store
                .load_all_storage_descriptors()
                .expect("failed to reload descriptors")
                .len(),
            1
        );
    }

    #[test]
    fn saves_finds_and_replaces_storage_descriptor_by_table_id() {
        let test_file = TestFile::new("upserts_table_storage_descriptor");
        let storage = FileStorage::open(test_file.path()).expect("failed to open storage");
        let mut store = SystemCatalogStore::open(storage).expect("failed to open system catalog");

        store
            .save_table(&table(1, "users", "id"))
            .expect("failed to save table");
        store
            .save_storage_descriptor(&descriptor(1, 10, &[11]))
            .expect("failed to save descriptor");
        store
            .save_storage_descriptor(&descriptor(2, 20, &[]))
            .expect("failed to save second descriptor");
        store
            .save_storage_descriptor(&descriptor(1, 10, &[11, 12]))
            .expect("failed to replace descriptor");

        let descriptors = store
            .load_all_storage_descriptors()
            .expect("failed to load descriptors");
        let users = store
            .find_storage_descriptor_by_table_id(TableId::new(1))
            .expect("failed to find users descriptor")
            .expect("users descriptor should exist");

        assert_eq!(descriptors.len(), 2);
        assert_eq!(users.page_ids(), &[10, 11, 12]);
        assert_eq!(
            store
                .find_storage_descriptor_by_table_id(TableId::new(99))
                .expect("failed to search missing descriptor"),
            None
        );
        assert_eq!(
            store
                .find_table_by_name("users")
                .expect("failed to find preserved table")
                .expect("users table should be preserved")
                .table_id(),
            TableId::new(1)
        );
    }
}
