use mini_rdbms_rs::catalog::{ColumnSchema, ColumnType, TableSchema, Value};
use mini_rdbms_rs::storage::{RowCodecError, decode_row, encode_row};

fn schema() -> TableSchema {
    TableSchema::new(
        1,
        "records",
        vec![
            ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
            ColumnSchema::new(2, "enabled", ColumnType::Bool, false, None),
            ColumnSchema::new(3, "label", ColumnType::Text, true, None),
            ColumnSchema::new(4, "payload", ColumnType::Bytes, false, None),
        ],
    )
    .unwrap()
}

#[test]
fn public_row_codec_round_trips_every_supported_value_type() {
    let schema = schema();
    let values = vec![
        Value::Int64(-42),
        Value::Bool(true),
        Value::Text("mini-rdbms".to_owned()),
        Value::Bytes(vec![0, 1, 255]),
    ];

    let encoded = encode_row(&schema, &values).unwrap();

    assert_eq!(decode_row(&schema, &encoded), Ok(values));
}

#[test]
fn public_row_codec_round_trips_null_values() {
    let schema = schema();
    let values = vec![
        Value::Int64(42),
        Value::Bool(false),
        Value::Null,
        Value::Bytes(Vec::new()),
    ];

    let encoded = encode_row(&schema, &values).unwrap();

    assert_eq!(decode_row(&schema, &encoded), Ok(values));
}

#[test]
fn public_row_decoder_rejects_a_corrupted_variable_reference() {
    let schema = schema();
    let values = [
        Value::Int64(42),
        Value::Bool(true),
        Value::Text("row".to_owned()),
        Value::Bytes(vec![1, 2]),
    ];
    let mut encoded = encode_row(&schema, &values).unwrap();
    let text_reference_offset = 17 + size_of::<i64>() + size_of::<u8>();
    encoded[text_reference_offset + size_of::<u32>()..text_reference_offset + 8]
        .copy_from_slice(&u32::MAX.to_le_bytes());

    assert_eq!(
        decode_row(&schema, &encoded),
        Err(RowCodecError::VariableValueOutOfBounds {
            column_index: 2,
            column_name: "label".to_owned(),
            offset: 0,
            length: u32::MAX as usize,
            payload_length: 5,
        })
    );
}
