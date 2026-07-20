use std::collections::HashSet;

use crate::catalog::{
    CatalogRepositoryError, CatalogRepositoryResult, ColumnSchema, ColumnType, TableId,
    TableSchema, TableStorageDescriptor,
};

pub const SYSTEM_CATALOG_FORMAT_VERSION: u16 = 2;

const SYSTEM_CATALOG_MAGIC: [u8; 8] = *b"MRDBCAT\0";
const VERSION_1: u16 = 1;
const VERSION_2_HEADER_LEN: usize = 28;

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct CatalogSnapshot {
    pub(crate) tables: Vec<TableSchema>,
    pub(crate) storage_descriptors: Vec<TableStorageDescriptor>,
}

/// Stable version 2 layout, with all integers encoded as little-endian:
///
/// ```text
/// header: magic[8], version:u16, flags:u16, table_count:u32,
///         descriptor_count:u32, payload_len:u64
/// payload: repeated(table_record_len:u32, table_record[table_record_len]),
///          repeated(descriptor_record_len:u32, descriptor_record[descriptor_record_len])
/// table: table_id:u64, name:string, column_count:u32, repeated(column)
/// column: column_id:u64, name:string, type:u8, nullable:u8, default:string?
/// descriptor: table_id:u64, root_page_id:u64, page_count:u32, repeated(page_id:u64)
/// string: byte_len:u32, utf8_bytes[byte_len]
/// string?: present:u8, string when present == 1
/// ```
pub(crate) fn serialize_catalog(catalog: &CatalogSnapshot) -> CatalogRepositoryResult<Vec<u8>> {
    let table_count = to_u32(catalog.tables.len(), "table count")?;
    let descriptor_count = to_u32(
        catalog.storage_descriptors.len(),
        "storage descriptor count",
    )?;
    let mut payload = Vec::new();

    for table in &catalog.tables {
        let record = serialize_table(table)?;
        write_u32(&mut payload, to_u32(record.len(), "table record length")?);
        payload.extend_from_slice(&record);
    }

    for descriptor in &catalog.storage_descriptors {
        let record = serialize_storage_descriptor(descriptor)?;
        write_u32(
            &mut payload,
            to_u32(record.len(), "storage descriptor record length")?,
        );
        payload.extend_from_slice(&record);
    }

    let payload_len = u64::try_from(payload.len()).map_err(|_| invalid_size("catalog payload"))?;
    let mut encoded = Vec::with_capacity(VERSION_2_HEADER_LEN + payload.len());
    encoded.extend_from_slice(&SYSTEM_CATALOG_MAGIC);
    write_u16(&mut encoded, SYSTEM_CATALOG_FORMAT_VERSION);
    write_u16(&mut encoded, 0);
    write_u32(&mut encoded, table_count);
    write_u32(&mut encoded, descriptor_count);
    write_u64(&mut encoded, payload_len);
    encoded.extend_from_slice(&payload);

    Ok(encoded)
}

pub(crate) fn deserialize_catalog(bytes: &[u8]) -> CatalogRepositoryResult<CatalogSnapshot> {
    let mut decoder = Decoder::new(bytes);
    let magic = decoder.read_bytes(SYSTEM_CATALOG_MAGIC.len(), "catalog magic")?;
    if magic != SYSTEM_CATALOG_MAGIC {
        return Err(invalid_format("catalog magic does not match"));
    }

    let version = decoder.read_u16("format version")?;
    if version != VERSION_1 && version != SYSTEM_CATALOG_FORMAT_VERSION {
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
    let descriptor_count = if version >= SYSTEM_CATALOG_FORMAT_VERSION {
        decoder.read_u32("storage descriptor count")?
    } else {
        0
    };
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

    let mut storage_descriptors = Vec::new();
    let mut descriptor_table_ids = HashSet::new();

    for _ in 0..descriptor_count {
        let record_len = payload_decoder.read_u32("storage descriptor record length")? as usize;
        let record = payload_decoder.read_bytes(record_len, "storage descriptor record")?;
        let descriptor = deserialize_storage_descriptor(record)?;

        if !descriptor_table_ids.insert(descriptor.table_id()) {
            return Err(invalid_format(format!(
                "duplicate storage descriptor for table id: {}",
                descriptor.table_id().value()
            )));
        }

        storage_descriptors.push(descriptor);
    }

    payload_decoder.finish("catalog payload")?;
    Ok(CatalogSnapshot {
        tables,
        storage_descriptors,
    })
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

fn serialize_storage_descriptor(
    descriptor: &TableStorageDescriptor,
) -> CatalogRepositoryResult<Vec<u8>> {
    let mut encoded = Vec::new();
    write_u64(&mut encoded, descriptor.table_id().value());
    write_u64(&mut encoded, descriptor.root_page_id());
    write_u32(
        &mut encoded,
        to_u32(descriptor.page_ids().len(), "table page count")?,
    );

    for page_id in descriptor.page_ids() {
        write_u64(&mut encoded, *page_id);
    }

    Ok(encoded)
}

fn deserialize_storage_descriptor(bytes: &[u8]) -> CatalogRepositoryResult<TableStorageDescriptor> {
    let mut decoder = Decoder::new(bytes);
    let table_id = TableId::new(decoder.read_u64("descriptor table id")?);
    let root_page_id = decoder.read_u64("root page id")?;
    let page_count = decoder.read_u32("table page count")?;
    let mut page_ids = Vec::new();
    let mut unique_page_ids = HashSet::new();

    for _ in 0..page_count {
        let page_id = decoder.read_u64("table page id")?;
        if !unique_page_ids.insert(page_id) {
            return Err(invalid_format(format!(
                "duplicate page id {page_id} for table id {}",
                table_id.value()
            )));
        }
        page_ids.push(page_id);
    }

    decoder.finish("storage descriptor record")?;

    if !unique_page_ids.contains(&root_page_id) {
        return Err(invalid_format(format!(
            "root page id {root_page_id} is not registered for table id {}",
            table_id.value()
        )));
    }

    let mut descriptor = TableStorageDescriptor::new(table_id, root_page_id);
    for page_id in page_ids {
        descriptor.add_page(page_id);
    }

    Ok(descriptor)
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

    fn catalog_with_schema_and_descriptor() -> CatalogSnapshot {
        let mut descriptor = TableStorageDescriptor::new(42, 7);
        descriptor.add_page(11);
        descriptor.add_page(15);

        CatalogSnapshot {
            tables: vec![schema_with_every_column_type()],
            storage_descriptors: vec![descriptor],
        }
    }

    fn serialize_version_1_tables(tables: &[TableSchema]) -> CatalogRepositoryResult<Vec<u8>> {
        let mut payload = Vec::new();
        for table in tables {
            let record = serialize_table(table)?;
            write_u32(&mut payload, to_u32(record.len(), "table record length")?);
            payload.extend_from_slice(&record);
        }

        let mut encoded = Vec::new();
        encoded.extend_from_slice(&SYSTEM_CATALOG_MAGIC);
        write_u16(&mut encoded, VERSION_1);
        write_u16(&mut encoded, 0);
        write_u32(&mut encoded, to_u32(tables.len(), "table count")?);
        write_u64(&mut encoded, payload.len() as u64);
        encoded.extend_from_slice(&payload);
        Ok(encoded)
    }

    #[test]
    fn round_trips_every_catalog_field() {
        let catalog = catalog_with_schema_and_descriptor();

        let encoded = serialize_catalog(&catalog).expect("failed to serialize catalog");
        let decoded = deserialize_catalog(&encoded).expect("failed to deserialize catalog");

        assert_eq!(decoded, catalog);
        assert_eq!(decoded.tables[0].table_id(), TableId::new(42));
        assert_eq!(decoded.storage_descriptors[0].page_ids(), &[7, 11, 15]);
    }

    #[test]
    fn reads_version_1_catalog_with_no_storage_descriptors() {
        let tables = vec![schema_with_every_column_type()];
        let encoded = serialize_version_1_tables(&tables).expect("failed to serialize v1 catalog");

        let decoded = deserialize_catalog(&encoded).expect("failed to deserialize v1 catalog");

        assert_eq!(decoded.tables, tables);
        assert!(decoded.storage_descriptors.is_empty());
    }

    #[test]
    fn rejects_unsupported_format_version() {
        let mut encoded =
            serialize_catalog(&CatalogSnapshot::default()).expect("failed to serialize catalog");
        encoded[8..10].copy_from_slice(&3_u16.to_le_bytes());

        let result = deserialize_catalog(&encoded);

        assert!(matches!(
            result,
            Err(CatalogRepositoryError::UnsupportedFormatVersion {
                found: 3,
                supported: SYSTEM_CATALOG_FORMAT_VERSION,
            })
        ));
    }

    #[test]
    fn rejects_truncated_catalog_payload() {
        let mut encoded = serialize_catalog(&catalog_with_schema_and_descriptor())
            .expect("failed to serialize catalog");
        encoded.pop();

        let result = deserialize_catalog(&encoded);

        assert!(matches!(
            result,
            Err(CatalogRepositoryError::InvalidFormat { .. })
        ));
    }
}
