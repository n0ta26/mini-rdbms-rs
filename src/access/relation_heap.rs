use crate::access::heap::{
    HeapScan, allocate_table_leaf_page, delete_record, find_writable_page_id, insert_record,
    read_record,
};
use crate::access::{AccessError, AccessMethod, AccessResult, PageAccessor, RecordId, TableScan};
use crate::catalog::{
    CatalogError, CatalogRepository, CatalogRepositoryError, TableId, TableSchema,
    TableStorageDescriptor, TableStorageRegistry,
};
use crate::page::PageManager;

/// Heap access adapter that resolves each relation through table storage metadata.
pub struct RelationHeapAccessMethod<A, P, R>
where
    A: PageAccessor,
    P: PageManager,
    R: CatalogRepository + TableStorageRegistry,
{
    page_accessor: A,
    page_manager: P,
    storage_registry: R,
}

impl<A, P, R> RelationHeapAccessMethod<A, P, R>
where
    A: PageAccessor,
    P: PageManager,
    R: CatalogRepository + TableStorageRegistry,
{
    pub fn new(page_accessor: A, page_manager: P, storage_registry: R) -> Self {
        Self {
            page_accessor,
            page_manager,
            storage_registry,
        }
    }

    pub fn storage_registry(&self) -> &R {
        &self.storage_registry
    }

    pub fn storage_registry_mut(&mut self) -> &mut R {
        &mut self.storage_registry
    }

    pub fn into_parts(self) -> (A, P, R) {
        (self.page_accessor, self.page_manager, self.storage_registry)
    }

    fn open_relation(&self, table_id: TableId) -> AccessResult<TableStorageDescriptor> {
        self.storage_registry
            .find_storage_descriptor_by_table_id(table_id)
            .map_err(|error| AccessError::TableStorage {
                table_id,
                message: error.to_string(),
            })?
            .ok_or(AccessError::TableNotFound { table_id })
    }

    fn save_relation(&mut self, descriptor: &TableStorageDescriptor) -> AccessResult<()> {
        let table_id = descriptor.table_id();
        self.storage_registry
            .save_storage_descriptor(descriptor)
            .map_err(|error| AccessError::TableStorage {
                table_id,
                message: error.to_string(),
            })
    }

    fn map_catalog_error(table_id: TableId, error: CatalogRepositoryError) -> AccessError {
        match error {
            CatalogRepositoryError::InvalidSchema(CatalogError::DuplicateTableName {
                table_name,
            }) => AccessError::DuplicateTableName { table_name },
            error => AccessError::TableStorage {
                table_id,
                message: error.to_string(),
            },
        }
    }

    fn ensure_record_belongs_to(
        descriptor: &TableStorageDescriptor,
        record_id: RecordId,
    ) -> AccessResult<()> {
        if descriptor.contains_page(record_id.page_id()) {
            return Ok(());
        }

        Err(AccessError::RecordNotInTable {
            table_id: descriptor.table_id(),
            record_id,
        })
    }
}

impl<A, P, R> AccessMethod for RelationHeapAccessMethod<A, P, R>
where
    A: PageAccessor,
    P: PageManager,
    R: CatalogRepository + TableStorageRegistry,
{
    fn create_table(&mut self, schema: &TableSchema) -> AccessResult<TableStorageDescriptor> {
        let table_id = schema.table_id();
        let existing = self
            .storage_registry
            .find_table_by_name(schema.table_name())
            .map_err(|error| Self::map_catalog_error(table_id, error))?;

        if existing.is_some() {
            return Err(AccessError::DuplicateTableName {
                table_name: schema.table_name().to_owned(),
            });
        }

        // Allocate and initialize the root before publishing either metadata entry.
        // A catalog failure may leave an unreachable page, but never a table with a
        // missing descriptor.
        let root_page_id = allocate_table_leaf_page(&mut self.page_accessor, &self.page_manager)?;
        let descriptor = TableStorageDescriptor::new(table_id, root_page_id);

        self.storage_registry
            .create_table(schema, &descriptor)
            .map_err(|error| Self::map_catalog_error(table_id, error))?;

        Ok(descriptor)
    }

    fn insert(&mut self, record: &[u8]) -> AccessResult<RecordId> {
        let _ = record;
        Err(AccessError::TableOperationUnsupported {
            operation: "insert without table_id",
        })
    }

    fn read(&self, record_id: RecordId) -> AccessResult<Vec<u8>> {
        read_record(&self.page_accessor, &self.page_manager, record_id)
    }

    fn delete(&mut self, record_id: RecordId) -> AccessResult<()> {
        delete_record(&mut self.page_accessor, &self.page_manager, record_id)
    }

    fn insert_into(&mut self, table_id: TableId, record: &[u8]) -> AccessResult<RecordId> {
        let mut descriptor = self.open_relation(table_id)?;
        let page_id = match find_writable_page_id(
            &self.page_accessor,
            &self.page_manager,
            descriptor.page_ids(),
            record,
        )? {
            Some(page_id) => page_id,
            None => {
                let page_id =
                    allocate_table_leaf_page(&mut self.page_accessor, &self.page_manager)?;
                descriptor.add_page(page_id);
                self.save_relation(&descriptor)?;
                page_id
            }
        };

        insert_record(&mut self.page_accessor, &self.page_manager, page_id, record)
    }

    fn scan_table(&self, table_id: TableId) -> AccessResult<TableScan<'_>> {
        let descriptor = self.open_relation(table_id)?;
        Ok(Box::new(HeapScan::new(
            &self.page_accessor,
            &self.page_manager,
            descriptor.page_ids(),
        )))
    }

    fn delete_in_table(&mut self, table_id: TableId, record_id: RecordId) -> AccessResult<()> {
        let descriptor = self.open_relation(table_id)?;
        Self::ensure_record_belongs_to(&descriptor, record_id)?;
        delete_record(&mut self.page_accessor, &self.page_manager, record_id)
    }
}
