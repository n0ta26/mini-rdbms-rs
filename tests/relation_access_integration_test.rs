use mini_rdbms_rs::access::{
    AccessError, AccessMethod, BufferPoolPageAccessor, HeapAccessMethod, RelationHeapAccessMethod,
};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::{
    SystemCatalogStore, TableId, TableStorageDescriptor, TableStorageRegistry,
};
use mini_rdbms_rs::disk::{PageId, StorageDiskManager};
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;
use std::path::Path;

const PAGE_SIZE: usize = 64;
const BUFFER_CAPACITY: usize = 4;
const USERS_TABLE_ID: TableId = TableId::new(10);
const ORDERS_TABLE_ID: TableId = TableId::new(20);

type TestDiskManager = StorageDiskManager<FileStorage>;
type TestBufferManager = LruBufferManager<TestDiskManager>;
type TestPageAccessor = BufferPoolPageAccessor<TestBufferManager>;
type TestCatalog = SystemCatalogStore<FileStorage>;
type TestRelationAccess =
    RelationHeapAccessMethod<TestPageAccessor, SlottedPageManager, TestCatalog>;

fn create_page_accessor(path: &Path) -> TestPageAccessor {
    let storage = FileStorage::open(path).expect("failed to open user storage");
    let disk_manager = StorageDiskManager::with_page_size(storage, PAGE_SIZE)
        .expect("failed to create disk manager");
    let buffer_manager = LruBufferManager::new(disk_manager, BUFFER_CAPACITY)
        .expect("failed to create buffer manager");
    BufferPoolPageAccessor::new(buffer_manager, PAGE_SIZE)
}

fn create_initial_relation(
    user_path: &Path,
    table_id: TableId,
    initial_record: &[u8],
) -> TableStorageDescriptor {
    let mut heap =
        HeapAccessMethod::new(create_page_accessor(user_path), SlottedPageManager::new());
    heap.insert(initial_record)
        .expect("failed to initialize relation root page");

    let page_ids = heap.page_ids();
    let mut descriptor = TableStorageDescriptor::new(table_id, page_ids[0]);
    for page_id in &page_ids[1..] {
        descriptor.add_page(*page_id);
    }
    descriptor
}

fn open_catalog(path: &Path) -> TestCatalog {
    let storage = FileStorage::open(path).expect("failed to open catalog storage");
    SystemCatalogStore::open(storage).expect("failed to open system catalog")
}

fn open_relation_access(user_path: &Path, catalog_path: &Path) -> TestRelationAccess {
    RelationHeapAccessMethod::new(
        create_page_accessor(user_path),
        SlottedPageManager::new(),
        open_catalog(catalog_path),
    )
}

fn scan_rows(access_method: &TestRelationAccess, table_id: TableId) -> Vec<(PageId, Vec<u8>)> {
    access_method
        .scan_table(table_id)
        .expect("failed to open table scan")
        .map(|result| {
            let (record_id, row) = result.expect("failed to scan table row");
            (record_id.page_id(), row)
        })
        .collect()
}

#[test]
fn relation_access_keeps_two_tables_isolated_after_reopen() {
    let user_file = TestFile::new("relation_access_two_table_user_storage");
    let catalog_file = TestFile::new("relation_access_two_table_catalog");
    let users_seed = vec![b'u'; 20];
    let orders_seed = vec![b'o'; 20];
    let users_inserted = vec![b'U'; 20];
    let orders_inserted = vec![b'O'; 20];

    let users_descriptor = create_initial_relation(user_file.path(), USERS_TABLE_ID, &users_seed);
    let orders_descriptor =
        create_initial_relation(user_file.path(), ORDERS_TABLE_ID, &orders_seed);
    assert_ne!(
        users_descriptor.root_page_id(),
        orders_descriptor.root_page_id()
    );

    {
        let mut catalog = open_catalog(catalog_file.path());
        catalog
            .save_storage_descriptor(&users_descriptor)
            .expect("failed to save users descriptor");
        catalog
            .save_storage_descriptor(&orders_descriptor)
            .expect("failed to save orders descriptor");
    }

    let (users_record_id, orders_record_id) = {
        let mut access_method = open_relation_access(user_file.path(), catalog_file.path());
        let users_record_id = access_method
            .insert_into(USERS_TABLE_ID, &users_inserted)
            .expect("failed to insert users row");
        let orders_record_id = access_method
            .insert_into(ORDERS_TABLE_ID, &orders_inserted)
            .expect("failed to insert orders row");

        assert!(matches!(
            access_method.delete_in_table(USERS_TABLE_ID, orders_record_id),
            Err(AccessError::RecordNotInTable {
                table_id: USERS_TABLE_ID,
                record_id,
            }) if record_id == orders_record_id
        ));

        (users_record_id, orders_record_id)
    };

    let mut reopened = open_relation_access(user_file.path(), catalog_file.path());
    assert!(matches!(
        reopened.scan_table(TableId::new(999)),
        Err(AccessError::TableNotFound { table_id }) if table_id == TableId::new(999)
    ));
    let users_rows = scan_rows(&reopened, USERS_TABLE_ID);
    let orders_rows = scan_rows(&reopened, ORDERS_TABLE_ID);

    assert_eq!(
        users_rows.iter().map(|(_, row)| row).collect::<Vec<_>>(),
        vec![&users_seed, &users_inserted]
    );
    assert_eq!(
        orders_rows.iter().map(|(_, row)| row).collect::<Vec<_>>(),
        vec![&orders_seed, &orders_inserted]
    );

    let users_page_ids = users_rows
        .iter()
        .map(|(page_id, _)| *page_id)
        .collect::<Vec<_>>();
    let orders_page_ids = orders_rows
        .iter()
        .map(|(page_id, _)| *page_id)
        .collect::<Vec<_>>();
    assert!(
        users_page_ids
            .iter()
            .all(|page_id| !orders_page_ids.contains(page_id))
    );

    let users_descriptor = reopened
        .storage_registry()
        .find_storage_descriptor_by_table_id(USERS_TABLE_ID)
        .expect("failed to find users descriptor")
        .expect("users descriptor should exist");
    let orders_descriptor = reopened
        .storage_registry()
        .find_storage_descriptor_by_table_id(ORDERS_TABLE_ID)
        .expect("failed to find orders descriptor")
        .expect("orders descriptor should exist");
    assert_eq!(users_descriptor.page_ids().len(), 2);
    assert_eq!(orders_descriptor.page_ids().len(), 2);

    reopened
        .delete_in_table(USERS_TABLE_ID, users_record_id)
        .expect("failed to delete users row");
    assert_eq!(
        scan_rows(&reopened, USERS_TABLE_ID)
            .into_iter()
            .map(|(_, row)| row)
            .collect::<Vec<_>>(),
        vec![users_seed]
    );
    assert_eq!(
        scan_rows(&reopened, ORDERS_TABLE_ID)
            .into_iter()
            .map(|(_, row)| row)
            .collect::<Vec<_>>(),
        vec![orders_seed, orders_inserted]
    );

    assert!(orders_descriptor.contains_page(orders_record_id.page_id()));
}
