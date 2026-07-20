use crate::disk::PageId;
use crate::page::PageError;
use crate::{access::RecordId, catalog::TableId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccessError {
    Page(PageError),

    PageNotFound {
        page_id: PageId,
    },

    NoWritablePage,

    InvalidAccessPage {
        page_id: PageId,
        message: String,
    },

    TableNotFound {
        table_id: TableId,
    },

    DuplicateTableName {
        table_name: String,
    },

    RecordNotInTable {
        table_id: TableId,
        record_id: RecordId,
    },

    TableStorage {
        table_id: TableId,
        message: String,
    },

    TableOperationUnsupported {
        operation: &'static str,
    },
}

pub type AccessResult<T> = Result<T, AccessError>;

impl From<PageError> for AccessError {
    fn from(error: PageError) -> Self {
        Self::Page(error)
    }
}
