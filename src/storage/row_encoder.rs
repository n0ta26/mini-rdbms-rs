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
