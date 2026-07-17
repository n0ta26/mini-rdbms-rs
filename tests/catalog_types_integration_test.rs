use mini_rdbms_rs::catalog::{ColumnSchema, ColumnType, Value};

#[test]
fn column_schema_and_runtime_values_share_the_public_type_model() {
    let payload = ColumnSchema::new(1, "payload", ColumnType::Bytes, true, None);
    let bytes = Value::Bytes(vec![0xde, 0xad, 0xbe, 0xef]);
    let text = Value::Text("not bytes".to_owned());
    let null = Value::Null;

    assert!(payload.data_type().is_compatible(&bytes));
    assert!(!payload.data_type().is_compatible(&text));
    assert!(payload.data_type().is_compatible(&null));
    assert!(payload.nullable());
    assert!(null.is_null());
}
