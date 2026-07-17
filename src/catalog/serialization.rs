use std::collections::HashSet;

use crate::catalog::{
    CatalogRepositoryError, CatalogRepositoryResult, ColumnSchema, ColumnType, TableSchema,
};

pub const SYSTEM_CATALOG_FORMAT_VERSION: u16 = 1;

const SYSTEM_CATALOG_MAGIC: [u8; 8] = *b"MRDBCAT\0";
const HEADER_LEN: usize = 24;

/// Stable version 1 layout, with all integers encoded as little-endian:
///
/// ```text
/// header: magic[8], version:u16, flags:u16, table_count:u32, payload_len:u64
/// payload: repeated(table_record_len:u32, table_record[table_record_len])
/// table: table_id:u64, name:string, column_count:u32, repeated(column)
/// column: column_id:u64, name:string, type:u8, nullable:u8, default:string?
/// string: byte_len:u32, utf8_bytes[byte_len]
/// string?: present:u8, string when present == 1
/// ```
pub(crate) fn serialize_tables(tables: &[TableSchema]) -> CatalogRepositoryResult<Vec<u8>> {
    let table_count = to_u32(tables.len(), "table count")?;
    let mut payload = Vec::new();

    for table in tables {
        let record = serialize_table(table)?;
        write_u32(&mut payload, to_u32(record.len(), "table record length")?);
        payload.extend_from_slice(&record);
    }

    let payload_len = u64::try_from(payload.len()).map_err(|_| invalid_size("catalog payload"))?;
    let mut encoded = Vec::with_capacity(HEADER_LEN + payload.len());
    encoded.extend_from_slice(&SYSTEM_CATALOG_MAGIC);
    write_u16(&mut encoded, SYSTEM_CATALOG_FORMAT_VERSION);
    write_u16(&mut encoded, 0);
    write_u32(&mut encoded, table_count);
    write_u64(&mut encoded, payload_len);
    encoded.extend_from_slice(&payload);

    Ok(encoded)
}

pub(crate) fn deserialize_tables(bytes: &[u8]) -> CatalogRepositoryResult<Vec<TableSchema>> {
    let mut decoder = Decoder::new(bytes);
    let magic = decoder.read_bytes(SYSTEM_CATALOG_MAGIC.len(), "catalog magic")?;
    if magic != SYSTEM_CATALOG_MAGIC {
        return Err(invalid_format("catalog magic does not match"));
    }

    let version = decoder.read_u16("format version")?;
    if version != SYSTEM_CATALOG_FORMAT_VERSION {
        return Err(CatalogRepositoryError::UnsupportedFormatVersion {
            found: version,
            supported: SYSTEM_CATALOG_FORMAT_VERSION,
        });
    }

    let flags = decoder.read_u16("header flags")?;
    if flags != 0 {
        return Err(invalid_format(format!(
            "unsupported header flags: {flags:#06x}"
        )));
    }

    let table_count = decoder.read_u32("table count")?;
    let payload_len = decoder.read_u64("payload length")?;
    let payload_len = usize::try_from(payload_len)
        .map_err(|_| invalid_format("payload length does not fit this platform"))?;
    let payload = decoder.read_bytes(payload_len, "catalog payload")?;
    decoder.finish("system catalog")?;

    let mut payload_decoder = Decoder::new(payload);
    let mut tables = Vec::new();
    let mut table_names = HashSet::new();

    for _ in 0..table_count {
        let record_len = payload_decoder.read_u32("table record length")? as usize;
        let record = payload_decoder.read_bytes(record_len, "table record")?;
        let table = deserialize_table(record)?;

        if !table_names.insert(table.table_name().to_owned()) {
            return Err(invalid_format(format!(
                "duplicate table name: {}",
                table.table_name()
            )));
        }

        tables.push(table);
    }

    payload_decoder.finish("catalog payload")?;
    Ok(tables)
}

fn serialize_table(table: &TableSchema) -> CatalogRepositoryResult<Vec<u8>> {
    let mut encoded = Vec::new();
    write_u64(&mut encoded, table.table_id().value());
    write_string(&mut encoded, table.table_name(), "table name")?;
    write_u32(&mut encoded, to_u32(table.columns().len(), "column count")?);

    for column in table.columns() {
        write_u64(&mut encoded, column.column_id());
        write_string(&mut encoded, column.name(), "column name")?;
        encoded.push(encode_column_type(column.data_type()));
        encoded.push(u8::from(column.nullable()));

        match column.default_expr() {
            Some(default_expr) => {
                encoded.push(1);
                write_string(&mut encoded, default_expr, "column default expression")?;
            }
            None => encoded.push(0),
        }
    }

    Ok(encoded)
}

fn deserialize_table(bytes: &[u8]) -> CatalogRepositoryResult<TableSchema> {
    let mut decoder = Decoder::new(bytes);
    let table_id = decoder.read_u64("table id")?;
    let table_name = decoder.read_string("table name")?;
    let column_count = decoder.read_u32("column count")?;
    let mut columns = Vec::new();

    for _ in 0..column_count {
        let column_id = decoder.read_u64("column id")?;
        let column_name = decoder.read_string("column name")?;
        let data_type = decode_column_type(decoder.read_u8("column type")?)?;
        let nullable = match decoder.read_u8("column nullability")? {
            0 => false,
            1 => true,
            value => {
                return Err(invalid_format(format!(
                    "invalid column nullability tag: {value}"
                )));
            }
        };
        let default_expr = match decoder.read_u8("default expression presence")? {
            0 => None,
            1 => Some(decoder.read_string("column default expression")?),
            value => {
                return Err(invalid_format(format!(
                    "invalid default expression presence tag: {value}"
                )));
            }
        };

        columns.push(ColumnSchema::new(
            column_id,
            column_name,
            data_type,
            nullable,
            default_expr,
        ));
    }

    decoder.finish("table record")?;
    TableSchema::new(table_id, table_name, columns).map_err(Into::into)
}

const fn encode_column_type(data_type: ColumnType) -> u8 {
    match data_type {
        ColumnType::Int64 => 1,
        ColumnType::Bool => 2,
        ColumnType::Text => 3,
        ColumnType::Bytes => 4,
    }
}

fn decode_column_type(value: u8) -> CatalogRepositoryResult<ColumnType> {
    match value {
        1 => Ok(ColumnType::Int64),
        2 => Ok(ColumnType::Bool),
        3 => Ok(ColumnType::Text),
        4 => Ok(ColumnType::Bytes),
        value => Err(invalid_format(format!("unknown column type tag: {value}"))),
    }
}

fn write_string(
    output: &mut Vec<u8>,
    value: &str,
    field: &'static str,
) -> CatalogRepositoryResult<()> {
    write_u32(output, to_u32(value.len(), field)?);
    output.extend_from_slice(value.as_bytes());
    Ok(())
}

fn write_u16(output: &mut Vec<u8>, value: u16) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn write_u32(output: &mut Vec<u8>, value: u32) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn write_u64(output: &mut Vec<u8>, value: u64) {
    output.extend_from_slice(&value.to_le_bytes());
}

fn to_u32(value: usize, field: &'static str) -> CatalogRepositoryResult<u32> {
    u32::try_from(value).map_err(|_| invalid_size(field))
}

fn invalid_size(field: &'static str) -> CatalogRepositoryError {
    invalid_format(format!("{field} exceeds the supported size"))
}

fn invalid_format(message: impl Into<String>) -> CatalogRepositoryError {
    CatalogRepositoryError::InvalidFormat {
        message: message.into(),
    }
}

struct Decoder<'a> {
    bytes: &'a [u8],
    offset: usize,
}

impl<'a> Decoder<'a> {
    const fn new(bytes: &'a [u8]) -> Self {
        Self { bytes, offset: 0 }
    }

    fn read_u8(&mut self, field: &'static str) -> CatalogRepositoryResult<u8> {
        Ok(self.read_bytes(1, field)?[0])
    }

    fn read_u16(&mut self, field: &'static str) -> CatalogRepositoryResult<u16> {
        let bytes = self.read_bytes(size_of::<u16>(), field)?;
        Ok(u16::from_le_bytes(bytes.try_into().expect("fixed size")))
    }

    fn read_u32(&mut self, field: &'static str) -> CatalogRepositoryResult<u32> {
        let bytes = self.read_bytes(size_of::<u32>(), field)?;
        Ok(u32::from_le_bytes(bytes.try_into().expect("fixed size")))
    }

    fn read_u64(&mut self, field: &'static str) -> CatalogRepositoryResult<u64> {
        let bytes = self.read_bytes(size_of::<u64>(), field)?;
        Ok(u64::from_le_bytes(bytes.try_into().expect("fixed size")))
    }

    fn read_string(&mut self, field: &'static str) -> CatalogRepositoryResult<String> {
        let len = self.read_u32(field)? as usize;
        let bytes = self.read_bytes(len, field)?;
        let value = std::str::from_utf8(bytes)
            .map_err(|error| invalid_format(format!("{field} is not valid UTF-8: {error}")))?;
        Ok(value.to_owned())
    }

    fn read_bytes(&mut self, len: usize, field: &'static str) -> CatalogRepositoryResult<&'a [u8]> {
        let end = self
            .offset
            .checked_add(len)
            .ok_or_else(|| invalid_format(format!("{field} length overflows")))?;
        let bytes = self.bytes.get(self.offset..end).ok_or_else(|| {
            invalid_format(format!(
                "truncated {field}: need {len} bytes at offset {}, total length is {}",
                self.offset,
                self.bytes.len()
            ))
        })?;
        self.offset = end;
        Ok(bytes)
    }

    fn finish(&self, structure: &'static str) -> CatalogRepositoryResult<()> {
        if self.offset != self.bytes.len() {
            return Err(invalid_format(format!(
                "trailing bytes in {structure}: {}",
                self.bytes.len() - self.offset
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::TableId;

    fn schema_with_every_column_type() -> TableSchema {
        TableSchema::new(
            42,
            "accounts",
            vec![
                ColumnSchema::new(1, "id", ColumnType::Int64, false, None),
                ColumnSchema::new(
                    2,
                    "enabled",
                    ColumnType::Bool,
                    false,
                    Some("true".to_owned()),
                ),
                ColumnSchema::new(
                    3,
                    "表示名",
                    ColumnType::Text,
                    true,
                    Some("'匿名'".to_owned()),
                ),
                ColumnSchema::new(4, "payload", ColumnType::Bytes, true, None),
            ],
        )
        .expect("schema should be valid")
    }

    #[test]
    fn round_trips_every_schema_field() {
        let tables = vec![schema_with_every_column_type()];

        let encoded = serialize_tables(&tables).expect("failed to serialize catalog");
        let decoded = deserialize_tables(&encoded).expect("failed to deserialize catalog");

        assert_eq!(decoded, tables);
        assert_eq!(decoded[0].table_id(), TableId::new(42));
    }

    #[test]
    fn rejects_unsupported_format_version() {
        let mut encoded = serialize_tables(&[]).expect("failed to serialize empty catalog");
        encoded[8..10].copy_from_slice(&2_u16.to_le_bytes());

        let result = deserialize_tables(&encoded);

        assert!(matches!(
            result,
            Err(CatalogRepositoryError::UnsupportedFormatVersion {
                found: 2,
                supported: SYSTEM_CATALOG_FORMAT_VERSION,
            })
        ));
    }

    #[test]
    fn rejects_truncated_catalog_payload() {
        let mut encoded =
            serialize_tables(&[schema_with_every_column_type()]).expect("failed to serialize");
        encoded.pop();

        let result = deserialize_tables(&encoded);

        assert!(matches!(
            result,
            Err(CatalogRepositoryError::InvalidFormat { .. })
        ));
    }
}
