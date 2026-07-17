mod error;
mod metadata;
mod types;

pub use error::{CatalogError, CatalogResult};
pub use metadata::{Catalog, ColumnSchema, TableId, TableSchema};
pub use types::{ColumnType, Value};
