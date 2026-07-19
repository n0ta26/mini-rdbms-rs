use mini_rdbms_rs::catalog::{ColumnSchema, ColumnType, TableSchema, Value};
use mini_rdbms_rs::storage::encode_row;

#[test]
fn public_row_encoder_produces_the_version_1_binary_layout() {
    let schema = TableSchema::new(
        1,
        "records",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(2, "label", ColumnType::Text, true, None),
            ColumnSchema::new(3, "payload", ColumnType::Bytes, false, None),
        ],
    )
    .unwrap();

    let encoded = encode_row(
        &schema,
        &[
            Value::Int64(42),
            Value::Null,
            Value::Bytes(vec![0xde, 0xad]),
        ],
    )
    .unwrap();

    let mut expected = Vec::new();
    expected.extend_from_slice(&1_u16.to_le_bytes());
    expected.extend_from_slice(&0_u16.to_le_bytes());
    expected.extend_from_slice(&3_u32.to_le_bytes());
    expected.extend_from_slice(&0_u64.to_le_bytes());
    expected.push(0b0000_0010);
    expected.extend_from_slice(&42_i64.to_le_bytes());
    expected.extend_from_slice(&[0; 8]);
    expected.extend_from_slice(&0_u32.to_le_bytes());
    expected.extend_from_slice(&2_u32.to_le_bytes());
    expected.extend_from_slice(&[0xde, 0xad]);

    assert_eq!(encoded, expected);
}
