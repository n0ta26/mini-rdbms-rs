use super::serialization::{deserialize_tables, serialize_tables};
use crate::catalog::{CatalogRepository, CatalogRepositoryResult, TableSchema};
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
            store.write_tables(&[])?;
        } else {
            store.read_tables()?;
        }

        Ok(store)
    }

    pub fn storage(&self) -> &S {
        &self.storage
    }

    pub fn into_storage(self) -> S {
        self.storage
    }

    fn read_tables(&self) -> CatalogRepositoryResult<Vec<TableSchema>> {
        let storage_len = self.storage.len()?;
        let storage_len = usize::try_from(storage_len).map_err(|_| {
            crate::catalog::CatalogRepositoryError::InvalidFormat {
                message: "system catalog is too large for this platform".to_owned(),
            }
        })?;
        let mut bytes = vec![0; storage_len];
        self.storage.read_exact_at(0, &mut bytes)?;
        deserialize_tables(&bytes)
    }

    fn write_tables(&self, tables: &[TableSchema]) -> CatalogRepositoryResult<()> {
        let bytes = serialize_tables(tables)?;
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
        self.read_tables()
    }

    fn save_table(&mut self, table: &TableSchema) -> CatalogRepositoryResult<()> {
        let mut tables = self.read_tables()?;

        if let Some(existing) = tables
            .iter_mut()
            .find(|existing| existing.table_name() == table.table_name())
        {
            *existing = table.clone();
        } else {
            tables.push(table.clone());
        }

        self.write_tables(&tables)
    }

    fn find_table_by_name(&self, table_name: &str) -> CatalogRepositoryResult<Option<TableSchema>> {
        Ok(self
            .read_tables()?
            .into_iter()
            .find(|table| table.table_name() == table_name))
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
}
