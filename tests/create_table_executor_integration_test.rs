use mini_rdbms_rs::access::{AccessMethod, BufferPoolPageAccessor, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::{
    CatalogRepository, ColumnSchema, ColumnType, SystemCatalogStore, TableId, TableSchema,
    TableStorageRegistry,
};
use mini_rdbms_rs::cli::executor::{
    AccessMethodExecutor, ExecutionOutput, ExecutionPlan, Executor, ExecutorError,
};
use mini_rdbms_rs::disk::StorageDiskManager;
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;
use std::path::Path;

const PAGE_SIZE: usize = 256;
const BUFFER_CAPACITY: usize = 4;
const USERS_TABLE_ID: TableId = TableId::new(10);

type TestDiskManager = StorageDiskManager<FileStorage>;
type TestBufferManager = LruBufferManager<TestDiskManager>;
type TestPageAccessor = BufferPoolPageAccessor<TestBufferManager>;
type TestCatalog = SystemCatalogStore<FileStorage>;
type TestAccessMethod = RelationHeapAccessMethod<TestPageAccessor, SlottedPageManager, TestCatalog>;
type TestExecutor = AccessMethodExecutor<TestAccessMethod>;

fn users_schema() -> TableSchema {
    TableSchema::new(
        USERS_TABLE_ID,
        "users",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(2, "name", ColumnType::Text, true, None),
        ],
    )
    .expect("schema should be valid")
}

fn open_executor(user_path: &Path, catalog_path: &Path) -> TestExecutor {
    let user_storage = FileStorage::open(user_path).expect("failed to open user storage");
    let disk_manager = StorageDiskManager::with_page_size(user_storage, PAGE_SIZE)
        .expect("failed to create disk manager");
    let buffer_manager = LruBufferManager::new(disk_manager, BUFFER_CAPACITY)
        .expect("failed to create buffer manager");
    let page_accessor = BufferPoolPageAccessor::new(buffer_manager, PAGE_SIZE);

    let catalog_storage = FileStorage::open(catalog_path).expect("failed to open catalog storage");
    let catalog = SystemCatalogStore::open(catalog_storage).expect("failed to open system catalog");
    let access_method =
        RelationHeapAccessMethod::new(page_accessor, SlottedPageManager::new(), catalog);

    AccessMethodExecutor::new(access_method)
}

#[test]
fn create_table_restores_schema_and_empty_relation_after_reopen() {
    let user_file = TestFile::new("create_table_user_storage");
    let catalog_file = TestFile::new("create_table_catalog_storage");
    let schema = users_schema();

    {
        let mut executor = open_executor(user_file.path(), catalog_file.path());

        let output = executor
            .execute(ExecutionPlan::CreateTable {
                schema: schema.clone(),
            })
            .expect("failed to execute create table");

        assert_eq!(
            output,
            ExecutionOutput::CreatedTable {
                table_id: USERS_TABLE_ID
            }
        );
    }

    let reopened = open_executor(user_file.path(), catalog_file.path());
    let catalog = reopened.access_method().storage_registry();
    assert_eq!(
        catalog
            .find_table_by_name("users")
            .expect("failed to find restored table"),
        Some(schema)
    );

    let descriptor = catalog
        .find_storage_descriptor_by_table_id(USERS_TABLE_ID)
        .expect("failed to find restored descriptor")
        .expect("descriptor should exist");
    assert_eq!(descriptor.root_page_id(), 0);
    assert_eq!(descriptor.page_ids(), &[0]);

    let rows = reopened
        .access_method()
        .scan_table(USERS_TABLE_ID)
        .expect("failed to open restored relation")
        .collect::<Result<Vec<_>, _>>()
        .expect("failed to scan restored relation");
    assert!(rows.is_empty());
}

#[test]
fn create_table_rejects_duplicate_name_without_allocating_another_root() {
    let user_file = TestFile::new("duplicate_create_table_user_storage");
    let catalog_file = TestFile::new("duplicate_create_table_catalog_storage");
    let mut executor = open_executor(user_file.path(), catalog_file.path());
    let schema = users_schema();

    executor
        .execute(ExecutionPlan::CreateTable {
            schema: schema.clone(),
        })
        .expect("failed to execute initial create table");

    let duplicate = executor.execute(ExecutionPlan::CreateTable { schema });

    assert_eq!(
        duplicate,
        Err(ExecutorError::DuplicateTableName {
            table_name: "users".to_owned()
        })
    );
    assert_eq!(
        std::fs::metadata(user_file.path())
            .expect("failed to inspect user storage")
            .len(),
        PAGE_SIZE as u64
    );

    let catalog = executor.access_method().storage_registry();
    assert_eq!(
        catalog
            .load_all_tables()
            .expect("failed to load tables")
            .len(),
        1
    );
    assert_eq!(
        catalog
            .load_all_storage_descriptors()
            .expect("failed to load descriptors")
            .len(),
        1
    );
}
