use crate::catalog::{ColumnSchema, ColumnType, TableSchema, Value};

use super::row_codec::{RowCodecError, RowCodecResult};
use super::row_layout::{
    ROW_COLUMN_COUNT_OFFSET, ROW_FLAGS_OFFSET, ROW_FLAGS_V1, ROW_FORMAT_VERSION,
    ROW_NULL_BITMAP_OFFSET, ROW_RESERVED_OFFSET, ROW_RESERVED_V1, ROW_VERSION_OFFSET,
    VARIABLE_VALUE_REFERENCE_SIZE, fixed_region_offset, variable_payload_offset,
};

const MAX_VARIABLE_VALUE_SIZE: usize = u32::MAX as usize;

/// Encodes typed values using the canonical version 1 row binary layout.
pub fn encode_row(schema: &TableSchema, values: &[Value]) -> RowCodecResult<Vec<u8>> {
    validate_value_count(schema.columns().len(), values.len())?;

    let column_count =
        u32::try_from(schema.columns().len()).map_err(|_| RowCodecError::TooManyColumns {
            actual: schema.columns().len(),
            maximum: u32::MAX as usize,
        })?;
    let layout = validate_values_and_measure(schema, values)?;
    let row_len = layout
        .variable_payload_offset
        .checked_add(layout.variable_payload_size)
        .ok_or(RowCodecError::RowTooLarge)?;

    let mut encoded = Vec::new();
    encoded
        .try_reserve_exact(row_len)
        .map_err(|_| RowCodecError::RowTooLarge)?;
    encoded.resize(layout.variable_payload_offset, 0);

    write_header(&mut encoded, column_count);
    encode_values(schema, values, layout.fixed_region_offset, &mut encoded);

    Ok(encoded)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ValidatedLayout {
    fixed_region_offset: usize,
    variable_payload_offset: usize,
    variable_payload_size: usize,
}

fn validate_value_count(column_count: usize, value_count: usize) -> RowCodecResult<()> {
    if value_count < column_count {
        return Err(RowCodecError::TooFewValues {
            expected: column_count,
            actual: value_count,
        });
    }
    if value_count > column_count {
        return Err(RowCodecError::TooManyValues {
            expected: column_count,
            actual: value_count,
        });
    }

    Ok(())
}

fn validate_values_and_measure(
    schema: &TableSchema,
    values: &[Value],
) -> RowCodecResult<ValidatedLayout> {
    let mut fixed_region_size = 0_usize;
    let mut variable_payload_size = 0_usize;

    for (column_index, (column, value)) in schema.columns().iter().zip(values).enumerate() {
        fixed_region_size = fixed_region_size
            .checked_add(fixed_slot_size(column.data_type()))
            .ok_or(RowCodecError::RowTooLarge)?;

        if value.is_null() {
            if !column.nullable() {
                return Err(RowCodecError::NotNullViolation {
                    column_index,
                    column_name: column.name().to_owned(),
                });
            }
            continue;
        }

        let actual = value
            .column_type()
            .expect("a non-NULL value always has a column type");
        if column.data_type() != actual {
            return Err(RowCodecError::TypeMismatch {
                column_index,
                column_name: column.name().to_owned(),
                expected: column.data_type(),
                actual,
            });
        }

        if let Some(bytes) = variable_value_bytes(value) {
            validate_variable_reference(column_index, column, variable_payload_size, bytes.len())?;
            variable_payload_size = variable_payload_size
                .checked_add(bytes.len())
                .ok_or(RowCodecError::RowTooLarge)?;
        }
    }

    let fixed_region_offset = fixed_region_offset(schema.columns().len());
    let variable_payload_offset =
        variable_payload_offset(schema.columns().len(), fixed_region_size)
            .ok_or(RowCodecError::RowTooLarge)?;

    Ok(ValidatedLayout {
        fixed_region_offset,
        variable_payload_offset,
        variable_payload_size,
    })
}

fn validate_variable_reference(
    column_index: usize,
    column: &ColumnSchema,
    offset: usize,
    length: usize,
) -> RowCodecResult<()> {
    if offset > MAX_VARIABLE_VALUE_SIZE {
        return Err(RowCodecError::VariableOffsetTooLarge {
            column_index,
            column_name: column.name().to_owned(),
            offset,
            maximum: MAX_VARIABLE_VALUE_SIZE,
        });
    }
    if length > MAX_VARIABLE_VALUE_SIZE {
        return Err(RowCodecError::ValueTooLarge {
            column_index,
            column_name: column.name().to_owned(),
            length,
            maximum: MAX_VARIABLE_VALUE_SIZE,
        });
    }

    Ok(())
}

fn write_header(encoded: &mut [u8], column_count: u32) {
    encoded[ROW_VERSION_OFFSET..ROW_FLAGS_OFFSET]
        .copy_from_slice(&ROW_FORMAT_VERSION.to_le_bytes());
    encoded[ROW_FLAGS_OFFSET..ROW_COLUMN_COUNT_OFFSET].copy_from_slice(&ROW_FLAGS_V1.to_le_bytes());
    encoded[ROW_COLUMN_COUNT_OFFSET..ROW_RESERVED_OFFSET]
        .copy_from_slice(&column_count.to_le_bytes());
    encoded[ROW_RESERVED_OFFSET..ROW_NULL_BITMAP_OFFSET]
        .copy_from_slice(&ROW_RESERVED_V1.to_le_bytes());
}

fn encode_values(
    schema: &TableSchema,
    values: &[Value],
    fixed_region_offset: usize,
    encoded: &mut Vec<u8>,
) {
    let variable_payload_offset = encoded.len();
    let mut fixed_value_offset = fixed_region_offset;

    for (column_index, (column, value)) in schema.columns().iter().zip(values).enumerate() {
        if value.is_null() {
            let bitmap_byte = ROW_NULL_BITMAP_OFFSET + column_index / u8::BITS as usize;
            let bitmap_bit = column_index % u8::BITS as usize;
            encoded[bitmap_byte] |= 1 << bitmap_bit;
        } else {
            match value {
                Value::Null => unreachable!("NULL values are handled before encoding"),
                Value::Int64(value) => {
                    encoded[fixed_value_offset..fixed_value_offset + size_of::<i64>()]
                        .copy_from_slice(&value.to_le_bytes());
                }
                Value::Bool(value) => encoded[fixed_value_offset] = u8::from(*value),
                Value::Text(value) => write_variable_value(
                    encoded,
                    fixed_value_offset,
                    variable_payload_offset,
                    value.as_bytes(),
                ),
                Value::Bytes(value) => write_variable_value(
                    encoded,
                    fixed_value_offset,
                    variable_payload_offset,
                    value,
                ),
            }
        }

        fixed_value_offset += fixed_slot_size(column.data_type());
    }
}

fn write_variable_value(
    encoded: &mut Vec<u8>,
    fixed_value_offset: usize,
    variable_payload_offset: usize,
    value: &[u8],
) {
    let payload_relative_offset = encoded.len() - variable_payload_offset;
    let offset = u32::try_from(payload_relative_offset)
        .expect("variable payload offset was validated before allocation");
    let length = u32::try_from(value.len())
        .expect("variable payload length was validated before allocation");
    let reference_end = fixed_value_offset + VARIABLE_VALUE_REFERENCE_SIZE;

    encoded[fixed_value_offset..fixed_value_offset + size_of::<u32>()]
        .copy_from_slice(&offset.to_le_bytes());
    encoded[fixed_value_offset + size_of::<u32>()..reference_end]
        .copy_from_slice(&length.to_le_bytes());
    encoded.extend_from_slice(value);
}

const fn fixed_slot_size(data_type: ColumnType) -> usize {
    match data_type {
        ColumnType::Int64 => size_of::<i64>(),
        ColumnType::Bool => size_of::<u8>(),
        ColumnType::Text | ColumnType::Bytes => VARIABLE_VALUE_REFERENCE_SIZE,
    }
}

fn variable_value_bytes(value: &Value) -> Option<&[u8]> {
    match value {
        Value::Text(value) => Some(value.as_bytes()),
        Value::Bytes(value) => Some(value),
        Value::Null | Value::Int64(_) | Value::Bool(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::row_layout::{
        ROW_HEADER_SIZE, fixed_region_offset, variable_payload_offset,
    };

    fn column(column_id: u64, name: &str, data_type: ColumnType, nullable: bool) -> ColumnSchema {
        ColumnSchema::new(column_id, name, data_type, nullable, None)
    }

    fn schema(columns: Vec<ColumnSchema>) -> TableSchema {
        TableSchema::new(1, "records", columns).expect("test schema must be valid")
    }

    #[test]
    fn encodes_every_supported_type_in_schema_order() {
        let schema = schema(vec![
            column(1, "id", ColumnType::Int64, false),
            column(2, "enabled", ColumnType::Bool, false),
            column(3, "label", ColumnType::Text, false),
            column(4, "payload", ColumnType::Bytes, false),
        ]);

        let encoded = encode_row(
            &schema,
            &[
                Value::Int64(-2),
                Value::Bool(true),
                Value::Text("é".to_owned()),
                Value::Bytes(vec![0, 255]),
            ],
        )
        .unwrap();

        assert_eq!(&encoded[0..2], &ROW_FORMAT_VERSION.to_le_bytes());
        assert_eq!(&encoded[2..4], &ROW_FLAGS_V1.to_le_bytes());
        assert_eq!(&encoded[4..8], &4_u32.to_le_bytes());
        assert_eq!(&encoded[8..ROW_HEADER_SIZE], &ROW_RESERVED_V1.to_le_bytes());
        assert_eq!(encoded[ROW_NULL_BITMAP_OFFSET], 0);

        let fixed_offset = fixed_region_offset(4);
        assert_eq!(fixed_offset, 17);
        assert_eq!(
            &encoded[fixed_offset..fixed_offset + 8],
            &(-2_i64).to_le_bytes()
        );
        assert_eq!(encoded[fixed_offset + 8], 1);
        assert_eq!(
            &encoded[fixed_offset + 9..fixed_offset + 13],
            &0_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 13..fixed_offset + 17],
            &2_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 17..fixed_offset + 21],
            &2_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 21..fixed_offset + 25],
            &2_u32.to_le_bytes()
        );

        let payload_offset = variable_payload_offset(4, 25).unwrap();
        assert_eq!(payload_offset, 42);
        assert_eq!(&encoded[payload_offset..], &[0xc3, 0xa9, 0, 255]);
    }

    #[test]
    fn encodes_null_bitmap_across_bytes_and_zero_fills_null_slots() {
        let schema = schema(
            (0_u64..9)
                .map(|index| column(index, &format!("flag_{index}"), ColumnType::Bool, true))
                .collect(),
        );
        let values = [
            Value::Null,
            Value::Bool(true),
            Value::Bool(false),
            Value::Bool(true),
            Value::Bool(false),
            Value::Bool(true),
            Value::Bool(false),
            Value::Null,
            Value::Null,
        ];

        let encoded = encode_row(&schema, &values).unwrap();

        assert_eq!(
            &encoded[ROW_NULL_BITMAP_OFFSET..ROW_NULL_BITMAP_OFFSET + 2],
            &[0b1000_0001, 0b0000_0001]
        );
        assert_eq!(
            &encoded[fixed_region_offset(9)..],
            &[0, 1, 0, 1, 0, 1, 0, 0, 0]
        );
    }

    #[test]
    fn encodes_empty_variable_values_with_canonical_references() {
        let schema = schema(vec![
            column(1, "first", ColumnType::Text, false),
            column(2, "payload", ColumnType::Bytes, false),
            column(3, "last", ColumnType::Text, false),
        ]);

        let encoded = encode_row(
            &schema,
            &[
                Value::Text(String::new()),
                Value::Bytes(vec![9]),
                Value::Text(String::new()),
            ],
        )
        .unwrap();

        let fixed_offset = fixed_region_offset(3);
        assert_eq!(&encoded[fixed_offset..fixed_offset + 8], &[0; 8]);
        assert_eq!(
            &encoded[fixed_offset + 8..fixed_offset + 12],
            &0_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 12..fixed_offset + 16],
            &1_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 16..fixed_offset + 20],
            &1_u32.to_le_bytes()
        );
        assert_eq!(
            &encoded[fixed_offset + 20..fixed_offset + 24],
            &0_u32.to_le_bytes()
        );
        assert_eq!(&encoded[variable_payload_offset(3, 24).unwrap()..], &[9]);
    }

    #[test]
    fn rejects_too_few_and_too_many_values() {
        let schema = schema(vec![
            column(1, "id", ColumnType::Int64, false),
            column(2, "enabled", ColumnType::Bool, false),
        ]);

        assert_eq!(
            encode_row(&schema, &[Value::Int64(1)]),
            Err(RowCodecError::TooFewValues {
                expected: 2,
                actual: 1,
            })
        );
        assert_eq!(
            encode_row(
                &schema,
                &[Value::Int64(1), Value::Bool(true), Value::Bool(false)]
            ),
            Err(RowCodecError::TooManyValues {
                expected: 2,
                actual: 3,
            })
        );
    }

    #[test]
    fn rejects_null_for_a_non_nullable_column_with_column_context() {
        let schema = schema(vec![
            column(1, "id", ColumnType::Int64, false),
            column(2, "enabled", ColumnType::Bool, false),
        ]);

        assert_eq!(
            encode_row(&schema, &[Value::Int64(1), Value::Null]),
            Err(RowCodecError::NotNullViolation {
                column_index: 1,
                column_name: "enabled".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_a_type_mismatch_with_column_context() {
        let schema = schema(vec![
            column(1, "id", ColumnType::Int64, false),
            column(2, "label", ColumnType::Text, false),
        ]);

        assert_eq!(
            encode_row(&schema, &[Value::Int64(1), Value::Bytes(vec![1, 2, 3])]),
            Err(RowCodecError::TypeMismatch {
                column_index: 1,
                column_name: "label".to_owned(),
                expected: ColumnType::Text,
                actual: ColumnType::Bytes,
            })
        );
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn rejects_a_variable_value_larger_than_the_reference_length() {
        let column = column(1, "payload", ColumnType::Bytes, false);
        let length = MAX_VARIABLE_VALUE_SIZE + 1;

        assert_eq!(
            validate_variable_reference(3, &column, 0, length),
            Err(RowCodecError::ValueTooLarge {
                column_index: 3,
                column_name: "payload".to_owned(),
                length,
                maximum: MAX_VARIABLE_VALUE_SIZE,
            })
        );
    }

    #[cfg(target_pointer_width = "64")]
    #[test]
    fn rejects_a_variable_offset_larger_than_the_reference_offset() {
        let column = column(1, "payload", ColumnType::Bytes, false);
        let offset = MAX_VARIABLE_VALUE_SIZE + 1;

        assert_eq!(
            validate_variable_reference(3, &column, offset, 0),
            Err(RowCodecError::VariableOffsetTooLarge {
                column_index: 3,
                column_name: "payload".to_owned(),
                offset,
                maximum: MAX_VARIABLE_VALUE_SIZE,
            })
        );
    }
}
