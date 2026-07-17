mod error;
mod metadata;

pub use error::{CatalogError, CatalogResult};
pub use metadata::{Catalog, ColumnSchema, TableId, TableSchema};
