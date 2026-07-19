# Row binary layout version 1

This document defines the canonical binary representation of one table row.
The row codec must use this layout so that encoded rows remain readable across
implementations and platforms.

Encoding and decoding row values are outside the scope of this document. The
constants and offset helpers required by a codec are provided by
`storage::row_layout`.

## Overview

A row consists of four contiguous regions:

```text
+------------------+-----------------+---------------------+------------------+
| header (16 bytes)| NULL bitmap     | fixed-length region | variable payload |
+------------------+-----------------+---------------------+------------------+
```

No implicit padding is inserted between regions or fields. A row's total byte
length is supplied by its containing record, such as a slotted-page entry, and
is not repeated in the row header.

## Byte order and alignment

- Every multi-byte integer is encoded in little-endian byte order.
- Fields are byte-packed and have no alignment requirement.
- Readers must decode integer fields from byte slices. They must not cast row
  addresses to aligned native integer pointers.
- Unless a field below explicitly permits another value, reserved bits and
  bytes must be zero.

## Header

The version 1 header is always 16 bytes.

| Offset | Size | Type  | Field          | Version 1 value |
|-------:|-----:|-------|----------------|-----------------|
| 0      | 2    | `u16` | format version | `1`             |
| 2      | 2    | `u16` | flags          | `0`             |
| 4      | 4    | `u32` | column count   | physical column count from the schema |
| 8      | 8    | `u64` | reserved       | `0`             |

The flags and reserved fields provide space for compatible extensions. A
version 1 reader must reject a row when either field is nonzero. It must also
reject an unsupported version or a column count that differs from the schema
used to decode the row.

## NULL bitmap

The NULL bitmap begins at offset 16 and contains one bit for every physical
column, including non-nullable columns. Its byte length is:

```text
bitmap_length = ceil(column_count / 8)
```

Column `i` uses byte `i / 8` and bit `i % 8`; in other words, columns are
assigned from the least-significant bit to the most-significant bit within a
byte. A set bit (`1`) means NULL and a clear bit (`0`) means non-NULL. Unused
high bits in the final bitmap byte must be zero.

## Fixed-length region

The fixed-length region starts immediately after the NULL bitmap:

```text
fixed_region_offset = 16 + bitmap_length
```

It contains one schema-defined slot per column, in physical schema order. No
type tag is stored in a row; the schema determines each slot's meaning and
size.

| Column type | Slot size | Representation |
|-------------|----------:|----------------|
| `Int64`     | 8 bytes   | little-endian two's-complement `i64` |
| `Bool`      | 1 byte    | `0` for false, `1` for true |
| `Text`      | 8 bytes   | variable-value reference |
| `Bytes`     | 8 bytes   | variable-value reference |

A variable-value reference contains two little-endian fields:

| Relative offset | Size | Type  | Meaning |
|----------------:|-----:|-------|---------|
| 0               | 4    | `u32` | byte offset relative to the start of the variable payload |
| 4               | 4    | `u32` | value length in bytes |

`Text` payload bytes are UTF-8. `Bytes` payload bytes have no additional
encoding. A non-NULL `Bool` value other than `0` or `1` is invalid.

Every column retains its fixed slot when NULL. An encoder must fill a NULL
column's slot with zero bytes, and a decoder must ignore that slot after
observing the NULL bit. Keeping the slot makes offsets independent of the
values in a particular row and gives NULL values one canonical encoding.

The offset of column `i` is the fixed-region offset plus the sum of the slot
sizes for columns before `i`. This is exposed as `fixed_value_offset`.

## Variable-length payload

The variable payload starts immediately after the final fixed slot:

```text
variable_payload_offset = fixed_region_offset + fixed_region_size
```

Non-NULL `Text` and `Bytes` values are appended without padding, in physical
schema order. Their fixed slots point into this region. A non-NULL empty value
has a length of zero and an offset equal to the current payload length; it adds
no payload bytes.

A reader must reject a reference whose offset plus length overflows or extends
beyond the row's variable payload. The `u32` fields limit an individual offset
and length to `u32::MAX`; the containing storage record can impose a smaller
limit.

## Example

For a four-column schema `[Int64, Bool, Text, Bytes]`:

- the header occupies offsets `0..16`;
- the one-byte NULL bitmap occupies `16..17`;
- the fixed region starts at `17` and has `8 + 1 + 8 + 8 = 25` bytes;
- the variable payload starts at offset `42`.

```text
0          16 17       25 26      34      42
| header   |N| Int64   |B| TextRef|BytesRef| variable payload ...
```

The matching implementation calculations are:

```rust
use mini_rdbms_rs::storage::row_layout::{
    fixed_region_offset, null_bitmap_len, variable_payload_offset,
};

assert_eq!(null_bitmap_len(4), 1);
assert_eq!(fixed_region_offset(4), 17);
assert_eq!(variable_payload_offset(4, 25), Some(42));
```

## Versioning rules

- A layout change that alters the meaning, order, or size of existing fields
  requires a new format version.
- A future version may define flag bits or use the reserved field. Version 1
  writers must leave both zero.
- Schema migration and converting already stored rows between versions are not
  part of version 1.
