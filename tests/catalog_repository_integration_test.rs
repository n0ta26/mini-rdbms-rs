use mini_rdbms_rs::catalog::{
    CatalogRepository, ColumnSchema, ColumnType, SystemCatalogStore, TableId, TableSchema,
    TableStorageDescriptor, TableStorageRegistry,
};
use mini_rdbms_rs::storage::{FileStorage, StorageEngine};
use mini_rdbms_rs::util::TestFile;

fn users_schema() -> TableSchema {
    TableSchema::new(
        10,
        "users",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(
                2,
                "display_name",
                ColumnType::Text,
                true,
                Some("'anonymous'".to_owned()),
            ),
            ColumnSchema::new(3, "active", ColumnType::Bool, false, None),
            ColumnSchema::new(4, "avatar", ColumnType::Bytes, true, None),
        ],
    )
    .expect("schema should be valid")
}

#[test]
fn system_catalog_restores_table_schemas_after_reopen() {
    let catalog_file = TestFile::new("restores_system_catalog_after_reopen");
    let expected = users_schema();

    {
        let storage = FileStorage::open(catalog_file.path()).expect("failed to open catalog file");
        let mut store =
            SystemCatalogStore::open(storage).expect("failed to initialize system catalog");
        store
            .save_table(&expected)
            .expect("failed to persist table schema");
    }

    let storage = FileStorage::open(catalog_file.path()).expect("failed to reopen catalog file");
    let store = SystemCatalogStore::open(storage).expect("failed to restore system catalog");

    assert_eq!(
        store
            .load_all_tables()
            .expect("failed to load restored schemas"),
        vec![expected.clone()]
    );
    assert_eq!(
        store
            .find_table_by_name("users")
            .expect("failed to find restored schema"),
        Some(expected)
    );
}

#[test]
fn system_catalog_restores_updated_storage_descriptor_after_reopen() {
    let catalog_file = TestFile::new("restores_storage_descriptor_after_reopen");
    let mut expected = TableStorageDescriptor::new(TableId::new(10), 4);
    expected.add_page(7);
    expected.add_page(9);

    {
        let storage = FileStorage::open(catalog_file.path()).expect("failed to open catalog file");
        let mut store =
            SystemCatalogStore::open(storage).expect("failed to initialize system catalog");

        store
            .save_table(&users_schema())
            .expect("failed to persist table schema");
        store
            .save_storage_descriptor(&TableStorageDescriptor::new(10, 4))
            .expect("failed to create storage descriptor");
        store
            .save_storage_descriptor(&expected)
            .expect("failed to update storage descriptor");
    }

    let storage = FileStorage::open(catalog_file.path()).expect("failed to reopen catalog file");
    let store = SystemCatalogStore::open(storage).expect("failed to restore system catalog");

    assert_eq!(
        store
            .load_all_storage_descriptors()
            .expect("failed to load restored descriptors"),
        vec![expected.clone()]
    );
    assert_eq!(
        store
            .find_storage_descriptor_by_table_id(TableId::new(10))
            .expect("failed to find restored descriptor"),
        Some(expected)
    );
    assert_eq!(
        store
            .find_table_by_name("users")
            .expect("failed to find restored schema"),
        Some(users_schema())
    );
}

#[test]
fn system_catalog_storage_is_separate_from_user_data_storage() {
    let user_file = TestFile::new("user_data_isolated_from_catalog");
    let catalog_file = TestFile::new("catalog_isolated_from_user_data");
    let user_storage = FileStorage::open(user_file.path()).expect("failed to open user storage");
    user_storage
        .write_exact_at(0, b"user-page-data")
        .expect("failed to write user data");

    let catalog_storage =
        FileStorage::open(catalog_file.path()).expect("failed to open catalog storage");
    let mut store =
        SystemCatalogStore::open(catalog_storage).expect("failed to initialize catalog");
    store
        .save_table(&users_schema())
        .expect("failed to persist schema");

    let mut user_data = [0; 14];
    user_storage
        .read_exact_at(0, &mut user_data)
        .expect("failed to read user data");

    assert_eq!(&user_data, b"user-page-data");
    assert_ne!(user_file.path(), catalog_file.path());
}
