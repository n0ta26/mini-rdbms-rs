use crate::catalog::{ColumnSchema, ColumnType, TableSchema, Value};

use super::row_codec::{RowCodecError, RowCodecResult};
use super::row_layout::{
    ROW_COLUMN_COUNT_OFFSET, ROW_FLAGS_OFFSET, ROW_FLAGS_V1, ROW_FORMAT_VERSION, ROW_HEADER_SIZE,
    ROW_NULL_BITMAP_OFFSET, ROW_RESERVED_OFFSET, ROW_RESERVED_V1, ROW_VERSION_OFFSET,
    VARIABLE_VALUE_REFERENCE_SIZE, fixed_region_offset, variable_payload_offset,
};

/// Decodes typed values from the canonical version 1 row binary layout.
pub fn decode_row(schema: &TableSchema, row_bytes: &[u8]) -> RowCodecResult<Vec<Value>> {
    validate_header(schema, row_bytes)?;

    let fixed_region_size = schema
        .columns()
        .iter()
        .try_fold(0_usize, |size, column| {
            size.checked_add(fixed_slot_size(column.data_type()))
        })
        .ok_or(RowCodecError::RowTooLarge)?;
    let variable_payload_offset =
        variable_payload_offset(schema.columns().len(), fixed_region_size)
            .ok_or(RowCodecError::RowTooLarge)?;
    validate_minimum_length(row_bytes, variable_payload_offset)?;
    validate_null_bitmap_padding(schema.columns().len(), row_bytes)?;

    let mut values = Vec::with_capacity(schema.columns().len());
    let mut fixed_value_offset = fixed_region_offset(schema.columns().len());

    for (column_index, column) in schema.columns().iter().enumerate() {
        let value = if is_null(row_bytes, column_index) {
            if !column.nullable() {
                return Err(RowCodecError::NotNullViolation {
                    column_index,
                    column_name: column.name().to_owned(),
                });
            }
            Value::Null
        } else {
            decode_value(
                column_index,
                column,
                row_bytes,
                fixed_value_offset,
                variable_payload_offset,
            )?
        };

        values.push(value);
        fixed_value_offset += fixed_slot_size(column.data_type());
    }

    Ok(values)
}

fn validate_header(schema: &TableSchema, row_bytes: &[u8]) -> RowCodecResult<()> {
    validate_minimum_length(row_bytes, ROW_HEADER_SIZE)?;

    let version = read_u16(row_bytes, ROW_VERSION_OFFSET);
    if version != ROW_FORMAT_VERSION {
        return Err(RowCodecError::UnsupportedVersion {
            expected: ROW_FORMAT_VERSION,
            actual: version,
        });
    }

    let flags = read_u16(row_bytes, ROW_FLAGS_OFFSET);
    if flags != ROW_FLAGS_V1 {
        return Err(RowCodecError::InvalidFlags { actual: flags });
    }

    let expected_column_count =
        u32::try_from(schema.columns().len()).map_err(|_| RowCodecError::TooManyColumns {
            actual: schema.columns().len(),
            maximum: u32::MAX as usize,
        })?;
    let column_count = read_u32(row_bytes, ROW_COLUMN_COUNT_OFFSET);
    if column_count != expected_column_count {
        return Err(RowCodecError::ColumnCountMismatch {
            expected: schema.columns().len(),
            actual: column_count,
        });
    }

    let reserved = read_u64(row_bytes, ROW_RESERVED_OFFSET);
    if reserved != ROW_RESERVED_V1 {
        return Err(RowCodecError::InvalidReserved { actual: reserved });
    }

    Ok(())
}

fn validate_minimum_length(row_bytes: &[u8], minimum: usize) -> RowCodecResult<()> {
    if row_bytes.len() < minimum {
        return Err(RowCodecError::RowTooShort {
            minimum,
            actual: row_bytes.len(),
        });
    }

    Ok(())
}

fn validate_null_bitmap_padding(column_count: usize, row_bytes: &[u8]) -> RowCodecResult<()> {
    let used_bits = column_count % u8::BITS as usize;
    if used_bits == 0 {
        return Ok(());
    }

    let final_bitmap_byte = ROW_NULL_BITMAP_OFFSET + column_count / u8::BITS as usize;
    let unused_bits_mask = u8::MAX << used_bits;
    let actual = row_bytes[final_bitmap_byte] & unused_bits_mask;
    if actual != 0 {
        return Err(RowCodecError::InvalidNullBitmapPadding { actual });
    }

    Ok(())
}

fn is_null(row_bytes: &[u8], column_index: usize) -> bool {
    let bitmap_byte = ROW_NULL_BITMAP_OFFSET + column_index / u8::BITS as usize;
    let bitmap_bit = column_index % u8::BITS as usize;
    row_bytes[bitmap_byte] & (1 << bitmap_bit) != 0
}

fn decode_value(
    column_index: usize,
    column: &ColumnSchema,
    row_bytes: &[u8],
    fixed_value_offset: usize,
    variable_payload_offset: usize,
) -> RowCodecResult<Value> {
    match column.data_type() {
        ColumnType::Int64 => Ok(Value::Int64(read_i64(row_bytes, fixed_value_offset))),
        ColumnType::Bool => decode_bool(column_index, column, row_bytes[fixed_value_offset]),
        ColumnType::Text | ColumnType::Bytes => decode_variable_value(
            column_index,
            column,
            row_bytes,
            fixed_value_offset,
            variable_payload_offset,
        ),
    }
}

fn decode_bool(column_index: usize, column: &ColumnSchema, encoded: u8) -> RowCodecResult<Value> {
    match encoded {
        0 => Ok(Value::Bool(false)),
        1 => Ok(Value::Bool(true)),
        actual => Err(RowCodecError::InvalidBool {
            column_index,
            column_name: column.name().to_owned(),
            actual,
        }),
    }
}

fn decode_variable_value(
    column_index: usize,
    column: &ColumnSchema,
    row_bytes: &[u8],
    fixed_value_offset: usize,
    variable_payload_offset: usize,
) -> RowCodecResult<Value> {
    let offset = read_u32(row_bytes, fixed_value_offset) as usize;
    let length = read_u32(row_bytes, fixed_value_offset + size_of::<u32>()) as usize;
    let payload_length = row_bytes.len() - variable_payload_offset;
    let payload_end = offset
        .checked_add(length)
        .filter(|end| *end <= payload_length);
    let Some(payload_end) = payload_end else {
        return Err(RowCodecError::VariableValueOutOfBounds {
            column_index,
            column_name: column.name().to_owned(),
            offset,
            length,
            payload_length,
        });
    };
    let value_bytes =
        &row_bytes[variable_payload_offset + offset..variable_payload_offset + payload_end];

    match column.data_type() {
        ColumnType::Text => {
            let text = std::str::from_utf8(value_bytes).map_err(|_| {
                RowCodecError::InvalidTextEncoding {
                    column_index,
                    column_name: column.name().to_owned(),
                }
            })?;
            Ok(Value::Text(text.to_owned()))
        }
        ColumnType::Bytes => Ok(Value::Bytes(value_bytes.to_vec())),
        ColumnType::Int64 | ColumnType::Bool => {
            unreachable!("only variable-length columns are decoded here")
        }
    }
}

const fn fixed_slot_size(data_type: ColumnType) -> usize {
    match data_type {
        ColumnType::Int64 => size_of::<i64>(),
        ColumnType::Bool => size_of::<u8>(),
        ColumnType::Text | ColumnType::Bytes => VARIABLE_VALUE_REFERENCE_SIZE,
    }
}

fn read_u16(row_bytes: &[u8], offset: usize) -> u16 {
    u16::from_le_bytes(
        row_bytes[offset..offset + size_of::<u16>()]
            .try_into()
            .expect("the row boundary was validated before reading a u16"),
    )
}

fn read_u32(row_bytes: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(
        row_bytes[offset..offset + size_of::<u32>()]
            .try_into()
            .expect("the row boundary was validated before reading a u32"),
    )
}

fn read_u64(row_bytes: &[u8], offset: usize) -> u64 {
    u64::from_le_bytes(
        row_bytes[offset..offset + size_of::<u64>()]
            .try_into()
            .expect("the row boundary was validated before reading a u64"),
    )
}

fn read_i64(row_bytes: &[u8], offset: usize) -> i64 {
    i64::from_le_bytes(
        row_bytes[offset..offset + size_of::<i64>()]
            .try_into()
            .expect("the row boundary was validated before reading an i64"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn column(column_id: u64, name: &str, data_type: ColumnType, nullable: bool) -> ColumnSchema {
        ColumnSchema::new(column_id, name, data_type, nullable, None)
    }

    fn schema(columns: Vec<ColumnSchema>) -> TableSchema {
        TableSchema::new(1, "records", columns).expect("test schema must be valid")
    }

    fn row_bytes(
        column_count: u32,
        null_bitmap: &[u8],
        fixed_region: &[u8],
        variable_payload: &[u8],
    ) -> Vec<u8> {
        let mut row = Vec::new();
        row.extend_from_slice(&ROW_FORMAT_VERSION.to_le_bytes());
        row.extend_from_slice(&ROW_FLAGS_V1.to_le_bytes());
        row.extend_from_slice(&column_count.to_le_bytes());
        row.extend_from_slice(&ROW_RESERVED_V1.to_le_bytes());
        row.extend_from_slice(null_bitmap);
        row.extend_from_slice(fixed_region);
        row.extend_from_slice(variable_payload);
        row
    }

    #[test]
    fn decodes_every_supported_type_in_schema_order() {
        let schema = schema(vec![
            column(1, "id", ColumnType::Int64, false),
            column(2, "enabled", ColumnType::Bool, false),
            column(3, "label", ColumnType::Text, false),
            column(4, "payload", ColumnType::Bytes, false),
        ]);
        let mut fixed_region = Vec::new();
        fixed_region.extend_from_slice(&(-2_i64).to_le_bytes());
        fixed_region.push(1);
        fixed_region.extend_from_slice(&0_u32.to_le_bytes());
        fixed_region.extend_from_slice(&2_u32.to_le_bytes());
        fixed_region.extend_from_slice(&2_u32.to_le_bytes());
        fixed_region.extend_from_slice(&2_u32.to_le_bytes());
        let row = row_bytes(4, &[0], &fixed_region, &[0xc3, 0xa9, 0, 255]);

        assert_eq!(
            decode_row(&schema, &row),
            Ok(vec![
                Value::Int64(-2),
                Value::Bool(true),
                Value::Text("é".to_owned()),
                Value::Bytes(vec![0, 255]),
            ])
        );
    }

    #[test]
    fn decodes_null_bitmap_across_bytes_and_ignores_null_slots() {
        let schema = schema(
            (0_u64..9)
                .map(|index| column(index, &format!("flag_{index}"), ColumnType::Bool, true))
                .collect(),
        );
        let row = row_bytes(
            9,
            &[0b1000_0001, 0b0000_0001],
            &[2, 1, 0, 1, 0, 1, 0, 2, 2],
            &[],
        );

        assert_eq!(
            decode_row(&schema, &row),
            Ok(vec![
                Value::Null,
                Value::Bool(true),
                Value::Bool(false),
                Value::Bool(true),
                Value::Bool(false),
                Value::Bool(true),
                Value::Bool(false),
                Value::Null,
                Value::Null,
            ])
        );
    }

    #[test]
    fn rejects_rows_shorter_than_the_header_or_fixed_region() {
        let schema = schema(vec![column(1, "id", ColumnType::Int64, false)]);

        assert_eq!(
            decode_row(&schema, &[0; ROW_HEADER_SIZE - 1]),
            Err(RowCodecError::RowTooShort {
                minimum: ROW_HEADER_SIZE,
                actual: ROW_HEADER_SIZE - 1,
            })
        );

        let truncated = row_bytes(1, &[0], &[], &[]);
        assert_eq!(
            decode_row(&schema, &truncated),
            Err(RowCodecError::RowTooShort {
                minimum: ROW_HEADER_SIZE + 1 + size_of::<i64>(),
                actual: ROW_HEADER_SIZE + 1,
            })
        );
    }

    #[test]
    fn rejects_invalid_version_1_header_fields() {
        let schema = schema(vec![column(1, "enabled", ColumnType::Bool, false)]);
        let valid = row_bytes(1, &[0], &[1], &[]);

        let mut unsupported_version = valid.clone();
        unsupported_version[ROW_VERSION_OFFSET..ROW_FLAGS_OFFSET]
            .copy_from_slice(&2_u16.to_le_bytes());
        assert_eq!(
            decode_row(&schema, &unsupported_version),
            Err(RowCodecError::UnsupportedVersion {
                expected: ROW_FORMAT_VERSION,
                actual: 2,
            })
        );

        let mut invalid_flags = valid.clone();
        invalid_flags[ROW_FLAGS_OFFSET..ROW_COLUMN_COUNT_OFFSET]
            .copy_from_slice(&1_u16.to_le_bytes());
        assert_eq!(
            decode_row(&schema, &invalid_flags),
            Err(RowCodecError::InvalidFlags { actual: 1 })
        );

        let mut wrong_column_count = valid.clone();
        wrong_column_count[ROW_COLUMN_COUNT_OFFSET..ROW_RESERVED_OFFSET]
            .copy_from_slice(&2_u32.to_le_bytes());
        assert_eq!(
            decode_row(&schema, &wrong_column_count),
            Err(RowCodecError::ColumnCountMismatch {
                expected: 1,
                actual: 2,
            })
        );

        let mut invalid_reserved = valid;
        invalid_reserved[ROW_RESERVED_OFFSET..ROW_NULL_BITMAP_OFFSET]
            .copy_from_slice(&1_u64.to_le_bytes());
        assert_eq!(
            decode_row(&schema, &invalid_reserved),
            Err(RowCodecError::InvalidReserved { actual: 1 })
        );
    }

    #[test]
    fn rejects_nonzero_unused_null_bitmap_bits() {
        let schema = schema(vec![column(1, "enabled", ColumnType::Bool, false)]);
        let row = row_bytes(1, &[0b1000_0000], &[1], &[]);

        assert_eq!(
            decode_row(&schema, &row),
            Err(RowCodecError::InvalidNullBitmapPadding {
                actual: 0b1000_0000,
            })
        );
    }

    #[test]
    fn rejects_null_for_a_non_nullable_column_with_column_context() {
        let schema = schema(vec![column(1, "enabled", ColumnType::Bool, false)]);
        let row = row_bytes(1, &[1], &[0], &[]);

        assert_eq!(
            decode_row(&schema, &row),
            Err(RowCodecError::NotNullViolation {
                column_index: 0,
                column_name: "enabled".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_a_noncanonical_boolean_with_column_context() {
        let schema = schema(vec![column(1, "enabled", ColumnType::Bool, false)]);
        let row = row_bytes(1, &[0], &[2], &[]);

        assert_eq!(
            decode_row(&schema, &row),
            Err(RowCodecError::InvalidBool {
                column_index: 0,
                column_name: "enabled".to_owned(),
                actual: 2,
            })
        );
    }

    #[test]
    fn rejects_an_out_of_bounds_variable_value_reference() {
        let schema = schema(vec![column(1, "payload", ColumnType::Bytes, false)]);
        let mut reference = Vec::new();
        reference.extend_from_slice(&1_u32.to_le_bytes());
        reference.extend_from_slice(&2_u32.to_le_bytes());
        let row = row_bytes(1, &[0], &reference, &[7, 8]);

        assert_eq!(
            decode_row(&schema, &row),
            Err(RowCodecError::VariableValueOutOfBounds {
                column_index: 0,
                column_name: "payload".to_owned(),
                offset: 1,
                length: 2,
                payload_length: 2,
            })
        );
    }

    #[test]
    fn rejects_invalid_utf8_text() {
        let schema = schema(vec![column(1, "label", ColumnType::Text, false)]);
        let mut reference = Vec::new();
        reference.extend_from_slice(&0_u32.to_le_bytes());
        reference.extend_from_slice(&1_u32.to_le_bytes());
        let row = row_bytes(1, &[0], &reference, &[0xff]);

        assert_eq!(
            decode_row(&schema, &row),
            Err(RowCodecError::InvalidTextEncoding {
                column_index: 0,
                column_name: "label".to_owned(),
            })
        );
    }

    #[test]
    fn rejects_every_truncation_of_a_variable_length_row_without_panicking() {
        let schema = schema(vec![column(1, "label", ColumnType::Text, false)]);
        let mut reference = Vec::new();
        reference.extend_from_slice(&0_u32.to_le_bytes());
        reference.extend_from_slice(&3_u32.to_le_bytes());
        let valid = row_bytes(1, &[0], &reference, b"row");

        for truncated_length in 0..valid.len() {
            assert!(
                decode_row(&schema, &valid[..truncated_length]).is_err(),
                "truncated length: {truncated_length}"
            );
        }
    }
}
