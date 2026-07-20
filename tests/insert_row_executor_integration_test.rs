use mini_rdbms_rs::access::{BufferPoolPageAccessor, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::{
    ColumnSchema, ColumnType, SystemCatalogStore, TableId, TableSchema, Value,
};
use mini_rdbms_rs::cli::executor::{
    AccessMethodExecutor, ExecutionOutput, ExecutionPlan, Executor,
};
use mini_rdbms_rs::disk::StorageDiskManager;
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::{FileStorage, decode_row};
use mini_rdbms_rs::util::TestFile;
use std::path::Path;

const PAGE_SIZE: usize = 256;
const BUFFER_CAPACITY: usize = 4;
const ACCOUNTS_TABLE_ID: TableId = TableId::new(10);

type TestDiskManager = StorageDiskManager<FileStorage>;
type TestBufferManager = LruBufferManager<TestDiskManager>;
type TestPageAccessor = BufferPoolPageAccessor<TestBufferManager>;
type TestCatalog = SystemCatalogStore<FileStorage>;
type TestAccessMethod = RelationHeapAccessMethod<TestPageAccessor, SlottedPageManager, TestCatalog>;
type TestExecutor = AccessMethodExecutor<TestAccessMethod>;

fn accounts_schema() -> TableSchema {
    TableSchema::new(
        ACCOUNTS_TABLE_ID,
        "accounts",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(
                2,
                "name",
                ColumnType::Text,
                false,
                Some("'anonymous'".to_owned()),
            ),
            ColumnSchema::new(
                3,
                "enabled",
                ColumnType::Bool,
                false,
                Some("TRUE".to_owned()),
            ),
            ColumnSchema::new(4, "note", ColumnType::Text, true, None),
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
fn insert_row_persists_default_completed_values_for_select_after_reopen() {
    let user_file = TestFile::new("insert_row_user_storage");
    let catalog_file = TestFile::new("insert_row_catalog_storage");
    let schema = accounts_schema();
    // These values mirror the planner output after omitted columns have been
    // completed from DEFAULT expressions and nullable columns with NULL.
    let values = vec![
        Value::Int64(7),
        Value::Text("anonymous".to_owned()),
        Value::Bool(true),
        Value::Null,
    ];

    let record_id = {
        let mut executor = open_executor(user_file.path(), catalog_file.path());
        executor
            .execute(ExecutionPlan::CreateTable {
                schema: schema.clone(),
            })
            .expect("failed to create accounts table");

        match executor
            .execute(ExecutionPlan::InsertRow {
                schema: schema.clone(),
                values: values.clone(),
            })
            .expect("failed to insert typed row")
        {
            ExecutionOutput::Inserted { record_id } => record_id,
            output => panic!("expected inserted output, got {output:?}"),
        }
    };

    let mut reopened = open_executor(user_file.path(), catalog_file.path());
    let selected = reopened
        .execute(ExecutionPlan::SelectById { record_id })
        .expect("failed to select inserted row");
    let ExecutionOutput::Selected { record } = selected else {
        panic!("expected selected output, got {selected:?}");
    };

    assert_eq!(
        decode_row(&schema, &record).expect("failed to decode selected row"),
        values
    );
}
