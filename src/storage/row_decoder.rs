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
