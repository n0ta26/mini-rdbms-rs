use std::path::Path;

use mini_rdbms_rs::access::{BufferPoolPageAccessor, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::{
    ColumnSchema, ColumnType, SystemCatalogStore, TableId, TableSchema, Value,
};
use mini_rdbms_rs::cli::executor::{
    AccessMethodExecutor, ExecutionOutput, ExecutionPlan, Executor, ExecutorResult, FilterEq,
    SeqScan,
};
use mini_rdbms_rs::disk::StorageDiskManager;
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;

const PAGE_SIZE: usize = 128;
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
            ColumnSchema::new(7, "segment", ColumnType::Text, true, None),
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

fn insert_rows(
    executor: &mut TestExecutor,
    schema: &TableSchema,
    rows: &[Vec<Value>],
) -> Vec<mini_rdbms_rs::access::RecordId> {
    rows.iter()
        .map(|values| {
            let output = executor
                .execute(ExecutionPlan::InsertRow {
                    schema: schema.clone(),
                    values: values.clone(),
                })
                .expect("failed to insert test row");
            let ExecutionOutput::Inserted { record_id } = output else {
                panic!("expected inserted output, got {output:?}");
            };
            record_id
        })
        .collect()
}

#[test]
fn sequential_scan_and_equality_filter_decode_rows_across_table_pages() {
    let user_file = TestFile::new("seq_scan_filter_user_storage");
    let catalog_file = TestFile::new("seq_scan_filter_catalog_storage");
    let schema = accounts_schema();
    let target = "target-segment-with-enough-bytes-to-fill-one-page".to_owned();
    let other = "other-segment-with-enough-bytes-to-fill-one-page!".to_owned();
    let values = vec![
        vec![Value::Int64(1), Value::Text(target.clone())],
        vec![Value::Int64(2), Value::Null],
        vec![Value::Int64(3), Value::Text(other)],
        vec![Value::Int64(4), Value::Text(target.clone())],
    ];

    let mut executor = open_executor(user_file.path(), catalog_file.path());
    executor
        .execute(ExecutionPlan::CreateTable {
            schema: schema.clone(),
        })
        .expect("failed to create accounts table");
    let record_ids = insert_rows(&mut executor, &schema, &values);
    assert!(
        record_ids
            .windows(2)
            .any(|pair| pair[0].page_id() != pair[1].page_id()),
        "test rows should span more than one table page"
    );

    let scanned = SeqScan::new(executor.access_method(), schema.clone())
        .expect("failed to open sequential scan")
        .collect::<ExecutorResult<Vec<_>>>()
        .expect("failed to scan table rows");
    assert_eq!(
        scanned
            .iter()
            .map(|row| row.record_id())
            .collect::<Vec<_>>(),
        record_ids
    );
    assert_eq!(
        scanned
            .iter()
            .map(|row| row.values().to_vec())
            .collect::<Vec<_>>(),
        values
    );

    let matching = FilterEq::new(
        SeqScan::new(executor.access_method(), schema.clone())
            .expect("failed to open scan for matching filter"),
        7,
        Value::Text(target),
    )
    .expect("failed to build matching filter")
    .collect::<ExecutorResult<Vec<_>>>()
    .expect("failed to evaluate matching filter");
    assert_eq!(
        matching
            .iter()
            .map(|row| row.record_id())
            .collect::<Vec<_>>(),
        vec![record_ids[0], record_ids[3]]
    );

    let missing = FilterEq::new(
        SeqScan::new(executor.access_method(), schema.clone())
            .expect("failed to open scan for non-matching filter"),
        1,
        Value::Int64(999),
    )
    .expect("failed to build non-matching filter")
    .collect::<ExecutorResult<Vec<_>>>()
    .expect("failed to evaluate non-matching filter");
    assert!(missing.is_empty());

    let null_matches = FilterEq::new(
        SeqScan::new(executor.access_method(), schema)
            .expect("failed to open scan for NULL filter"),
        7,
        Value::Null,
    )
    .expect("failed to build NULL filter")
    .collect::<ExecutorResult<Vec<_>>>()
    .expect("failed to evaluate NULL filter");
    assert_eq!(null_matches[0].record_id(), record_ids[1]);
}
