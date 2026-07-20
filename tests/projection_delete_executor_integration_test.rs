use std::path::Path;

use mini_rdbms_rs::access::{BufferPoolPageAccessor, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::{
    ColumnSchema, ColumnType, SystemCatalogStore, TableId, TableSchema, Value,
};
use mini_rdbms_rs::cli::executor::{
    AccessMethodExecutor, DeleteRows, ExecutionOutput, ExecutionPlan, Executor, ExecutorResult,
    FilterEq, Projection, SeqScan,
};
use mini_rdbms_rs::disk::StorageDiskManager;
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;

const PAGE_SIZE: usize = 192;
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
            ColumnSchema::new(7, "segment", ColumnType::Text, false, None),
            ColumnSchema::new(9, "owner", ColumnType::Text, false, None),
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

fn insert_rows(executor: &mut TestExecutor, schema: &TableSchema, rows: &[Vec<Value>]) {
    for values in rows {
        executor
            .execute(ExecutionPlan::InsertRow {
                schema: schema.clone(),
                values: values.clone(),
            })
            .expect("failed to insert test row");
    }
}

#[test]
fn projected_select_and_filtered_delete_compose_with_table_storage() {
    let user_file = TestFile::new("projection_delete_user_storage");
    let catalog_file = TestFile::new("projection_delete_catalog_storage");
    let schema = accounts_schema();
    let target_segment = "enterprise".to_owned();
    let initial_rows = vec![
        vec![
            Value::Int64(1),
            Value::Text(target_segment.clone()),
            Value::Text("Alice".to_owned()),
        ],
        vec![
            Value::Int64(2),
            Value::Text("personal".to_owned()),
            Value::Text("Bob".to_owned()),
        ],
        vec![
            Value::Int64(3),
            Value::Text(target_segment.clone()),
            Value::Text("Carol".to_owned()),
        ],
        vec![
            Value::Int64(4),
            Value::Text("personal".to_owned()),
            Value::Text("Dave".to_owned()),
        ],
    ];

    let mut executor = open_executor(user_file.path(), catalog_file.path());
    executor
        .execute(ExecutionPlan::CreateTable {
            schema: schema.clone(),
        })
        .expect("failed to create accounts table");
    insert_rows(&mut executor, &schema, &initial_rows);

    let selected = Projection::new(
        FilterEq::new(
            SeqScan::new(executor.access_method(), schema.clone())
                .expect("failed to open scan for projection"),
            7,
            Value::Text(target_segment.clone()),
        )
        .expect("failed to build projection filter"),
        [9, 1],
    )
    .expect("failed to build projection")
    .execute()
    .expect("failed to execute projection");

    let ExecutionOutput::SelectedRows { columns, rows } = selected else {
        panic!("expected selected rows output, got {selected:?}");
    };
    assert_eq!(
        columns
            .iter()
            .map(ColumnSchema::column_id)
            .collect::<Vec<_>>(),
        vec![9, 1]
    );
    assert_eq!(
        rows,
        vec![
            vec![Value::Text("Alice".to_owned()), Value::Int64(1)],
            vec![Value::Text("Carol".to_owned()), Value::Int64(3)],
        ]
    );

    let matching_record_ids = FilterEq::new(
        SeqScan::new(executor.access_method(), schema.clone())
            .expect("failed to open scan for delete"),
        7,
        Value::Text(target_segment),
    )
    .expect("failed to build delete filter")
    .map(|result| result.map(|row| row.record_id()))
    .collect::<ExecutorResult<Vec<_>>>()
    .expect("failed to collect matching record IDs");

    let deleted = DeleteRows::new(ACCOUNTS_TABLE_ID, matching_record_ids)
        .execute(executor.access_method_mut())
        .expect("failed to delete matching rows");
    assert_eq!(deleted, ExecutionOutput::Deleted { affected_rows: 2 });

    let remaining_rows = SeqScan::new(executor.access_method(), schema)
        .expect("failed to open scan after delete")
        .map(|result| result.map(|row| row.into_parts().1))
        .collect::<ExecutorResult<Vec<_>>>()
        .expect("failed to scan remaining rows");
    assert_eq!(
        remaining_rows,
        vec![initial_rows[1].clone(), initial_rows[3].clone()]
    );
}
