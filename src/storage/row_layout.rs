//! Constants and offset calculations for the version 1 row binary layout.

/// Current row binary format version.
pub const ROW_FORMAT_VERSION: u16 = 1;

/// Byte offset of the format version in a row header.
pub const ROW_VERSION_OFFSET: usize = 0;

/// Byte offset of the flags field in a row header.
pub const ROW_FLAGS_OFFSET: usize = ROW_VERSION_OFFSET + size_of::<u16>();

/// Byte offset of the column count in a row header.
pub const ROW_COLUMN_COUNT_OFFSET: usize = ROW_FLAGS_OFFSET + size_of::<u16>();

/// Byte offset of the reserved field in a row header.
pub const ROW_RESERVED_OFFSET: usize = ROW_COLUMN_COUNT_OFFSET + size_of::<u32>();

/// Total byte length of a version 1 row header.
pub const ROW_HEADER_SIZE: usize = ROW_RESERVED_OFFSET + size_of::<u64>();

/// Byte offset at which the NULL bitmap begins.
pub const ROW_NULL_BITMAP_OFFSET: usize = ROW_HEADER_SIZE;

/// Number of columns represented by one byte in the NULL bitmap.
pub const NULL_BITMAP_COLUMNS_PER_BYTE: usize = u8::BITS as usize;

/// Value required in the version 1 flags field.
pub const ROW_FLAGS_V1: u16 = 0;

/// Value required in the version 1 reserved field.
pub const ROW_RESERVED_V1: u64 = 0;

/// Byte length of a variable-length value's payload-relative offset.
pub const VARIABLE_VALUE_OFFSET_SIZE: usize = size_of::<u32>();

/// Byte length of a variable-length value's payload length.
pub const VARIABLE_VALUE_LENGTH_SIZE: usize = size_of::<u32>();

/// Byte length of a variable-length value reference in the fixed region.
pub const VARIABLE_VALUE_REFERENCE_SIZE: usize =
    VARIABLE_VALUE_OFFSET_SIZE + VARIABLE_VALUE_LENGTH_SIZE;

/// Returns the number of bytes needed to represent `column_count` NULL bits.
pub const fn null_bitmap_len(column_count: usize) -> usize {
    let full_bytes = column_count / NULL_BITMAP_COLUMNS_PER_BYTE;
    let partial_byte = if column_count % NULL_BITMAP_COLUMNS_PER_BYTE == 0 {
        0
    } else {
        1
    };

    full_bytes + partial_byte
}

/// Returns the byte offset at which the fixed-length region begins.
pub const fn fixed_region_offset(column_count: usize) -> usize {
    ROW_NULL_BITMAP_OFFSET + null_bitmap_len(column_count)
}

/// Returns a column's byte offset in the fixed-length region.
///
/// `preceding_columns_size` is the sum of the fixed slot sizes of every column
/// before the target column. `None` is returned if the resulting offset cannot
/// be represented by `usize`.
pub const fn fixed_value_offset(
    column_count: usize,
    preceding_columns_size: usize,
) -> Option<usize> {
    fixed_region_offset(column_count).checked_add(preceding_columns_size)
}

/// Returns the byte offset at which the variable-length payload begins.
///
/// `fixed_region_size` is the sum of every column's fixed slot size. `None` is
/// returned if the resulting offset cannot be represented by `usize`.
pub const fn variable_payload_offset(
    column_count: usize,
    fixed_region_size: usize,
) -> Option<usize> {
    fixed_region_offset(column_count).checked_add(fixed_region_size)
}
