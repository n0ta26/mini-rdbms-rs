mod error;
mod metadata;
mod repository;
mod repository_error;
mod serialization;
mod storage_registry;
mod system_store;
mod types;

pub use error::{CatalogError, CatalogResult};
pub use metadata::{Catalog, ColumnSchema, TableId, TableSchema, TableStorageDescriptor};
pub use repository::CatalogRepository;
pub use repository_error::{CatalogRepositoryError, CatalogRepositoryResult};
pub use serialization::SYSTEM_CATALOG_FORMAT_VERSION;
pub use storage_registry::TableStorageRegistry;
pub use system_store::SystemCatalogStore;
pub use types::{ColumnType, Value};
