use std::fmt;

use crate::catalog::CatalogError;
use crate::storage::StorageError;

pub type CatalogRepositoryResult<T> = Result<T, CatalogRepositoryError>;

#[derive(Debug)]
pub enum CatalogRepositoryError {
    Storage(StorageError),
    InvalidFormat { message: String },
    UnsupportedFormatVersion { found: u16, supported: u16 },
    InvalidSchema(CatalogError),
}

impl fmt::Display for CatalogRepositoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Storage(error) => write!(formatter, "catalog storage error: {error}"),
            Self::InvalidFormat { message } => {
                write!(formatter, "invalid system catalog format: {message}")
            }
            Self::UnsupportedFormatVersion { found, supported } => write!(
                formatter,
                "unsupported system catalog format version {found}; supported version is {supported}"
            ),
            Self::InvalidSchema(error) => write!(formatter, "invalid catalog schema: {error}"),
        }
    }
}

impl std::error::Error for CatalogRepositoryError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Storage(error) => Some(error),
            Self::InvalidSchema(error) => Some(error),
            Self::InvalidFormat { .. } | Self::UnsupportedFormatVersion { .. } => None,
        }
    }
}

impl From<StorageError> for CatalogRepositoryError {
    fn from(error: StorageError) -> Self {
        Self::Storage(error)
    }
}

impl From<CatalogError> for CatalogRepositoryError {
    fn from(error: CatalogError) -> Self {
        Self::InvalidSchema(error)
    }
}
