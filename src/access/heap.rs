use crate::access::{AccessError, AccessMethod, AccessResult, PageAccessor, RecordId, TableScan};
use crate::disk::PageId;
use crate::page::{PageManager, PageType, SlotId};

pub(super) fn find_writable_page_id<A, P>(
    page_accessor: &A,
    page_manager: &P,
    page_ids: &[PageId],
    record: &[u8],
) -> AccessResult<Option<PageId>>
where
    A: PageAccessor,
    P: PageManager,
{
    for page_id in page_ids {
        let page = page_accessor.read_page(*page_id)?;
        validate_table_leaf_page(page_manager, *page_id, &page)?;

        let free_space_size = page_manager.free_space_size(&page)?;

        if free_space_size >= record.len() {
            return Ok(Some(*page_id));
        }
    }

    Ok(None)
}

pub(super) fn allocate_table_leaf_page<A, P>(
    page_accessor: &mut A,
    page_manager: &P,
) -> AccessResult<PageId>
where
    A: PageAccessor,
    P: PageManager,
{
    let page_id = page_accessor.allocate_page()?;
    let mut page = vec![0_u8; page_accessor.page_size()];

    page_manager.init_page(&mut page, page_id, PageType::TableLeaf)?;
    page_accessor.write_page(page_id, &page)?;

    Ok(page_id)
}

pub(super) fn insert_record<A, P>(
    page_accessor: &mut A,
    page_manager: &P,
    page_id: PageId,
    record: &[u8],
) -> AccessResult<RecordId>
where
    A: PageAccessor,
    P: PageManager,
{
    let mut page = page_accessor.read_page(page_id)?;
    validate_table_leaf_page(page_manager, page_id, &page)?;

    let slot_id = page_manager.insert_record(&mut page, record)?;
    page_accessor.write_page(page_id, &page)?;

    Ok(RecordId::new(page_id, slot_id))
}

pub(super) fn read_record<A, P>(
    page_accessor: &A,
    page_manager: &P,
    record_id: RecordId,
) -> AccessResult<Vec<u8>>
where
    A: PageAccessor,
    P: PageManager,
{
    let page_id = record_id.page_id();
    let page = page_accessor.read_page(page_id)?;
    validate_table_leaf_page(page_manager, page_id, &page)?;

    Ok(page_manager
        .read_record(&page, record_id.slot_id())?
        .to_vec())
}

pub(super) fn delete_record<A, P>(
    page_accessor: &mut A,
    page_manager: &P,
    record_id: RecordId,
) -> AccessResult<()>
where
    A: PageAccessor,
    P: PageManager,
{
    let page_id = record_id.page_id();
    let mut page = page_accessor.read_page(page_id)?;
    validate_table_leaf_page(page_manager, page_id, &page)?;

    page_manager.delete_record(&mut page, record_id.slot_id())?;
    page_accessor.write_page(page_id, &page)?;

    Ok(())
}

pub(super) fn validate_table_leaf_page<P>(
    page_manager: &P,
    page_id: PageId,
    page: &[u8],
) -> AccessResult<()>
where
    P: PageManager,
{
    let page_type = page_manager.page_type(page)?;

    if page_type != PageType::TableLeaf {
        return Err(AccessError::InvalidAccessPage {
            page_id,
            message: format!("expected TableLeaf page, but got {page_type:?}"),
        });
    }

    Ok(())
}

pub(super) struct HeapScan<'a, A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    page_accessor: &'a A,
    page_manager: &'a P,
    page_ids: Vec<PageId>,
    next_page_index: usize,
    current_page: Option<(PageId, Vec<u8>, SlotId)>,
    next_slot_id: SlotId,
}

impl<'a, A, P> HeapScan<'a, A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    pub(super) fn new(page_accessor: &'a A, page_manager: &'a P, page_ids: &[PageId]) -> Self {
        Self {
            page_accessor,
            page_manager,
            page_ids: page_ids.to_vec(),
            next_page_index: 0,
            current_page: None,
            next_slot_id: 0,
        }
    }

    fn load_next_page(&mut self) -> AccessResult<bool> {
        let Some(page_id) = self.page_ids.get(self.next_page_index).copied() else {
            return Ok(false);
        };
        self.next_page_index += 1;

        let page = self.page_accessor.read_page(page_id)?;
        validate_table_leaf_page(self.page_manager, page_id, &page)?;
        let slot_count = self.page_manager.slot_count(&page)?;

        self.current_page = Some((page_id, page, slot_count));
        self.next_slot_id = 0;
        Ok(true)
    }
}

impl<A, P> Iterator for HeapScan<'_, A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    type Item = AccessResult<(RecordId, Vec<u8>)>;

    fn next(&mut self) -> Option<Self::Item> {
        loop {
            if let Some((page_id, page, slot_count)) = &self.current_page
                && self.next_slot_id < *slot_count
            {
                let slot_id = self.next_slot_id;
                self.next_slot_id += 1;

                return match self.page_manager.read_record(page, slot_id) {
                    Ok(record) => Some(Ok((RecordId::new(*page_id, slot_id), record.to_vec()))),
                    Err(crate::page::PageError::DeletedSlot { .. }) => continue,
                    Err(error) => Some(Err(error.into())),
                };
            }

            self.current_page = None;
            match self.load_next_page() {
                Ok(true) => {}
                Ok(false) => return None,
                Err(error) => return Some(Err(error)),
            }
        }
    }
}

pub struct HeapAccessMethod<A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    page_accessor: A,
    page_manager: P,
    page_ids: Vec<PageId>,
}

impl<A, P> HeapAccessMethod<A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    pub fn new(page_accessor: A, page_manager: P) -> Self {
        Self {
            page_accessor,
            page_manager,
            page_ids: Vec::new(),
        }
    }

    pub fn with_pages(page_accessor: A, page_manager: P, page_ids: Vec<PageId>) -> Self {
        Self {
            page_accessor,
            page_manager,
            page_ids,
        }
    }

    pub fn page_ids(&self) -> &[PageId] {
        &self.page_ids
    }

    pub fn scan(&self) -> TableScan<'_> {
        Box::new(HeapScan::new(
            &self.page_accessor,
            &self.page_manager,
            &self.page_ids,
        ))
    }

    fn find_writable_page_id(&self, record: &[u8]) -> AccessResult<Option<PageId>> {
        find_writable_page_id(
            &self.page_accessor,
            &self.page_manager,
            &self.page_ids,
            record,
        )
    }

    fn allocate_table_leaf_page(&mut self) -> AccessResult<PageId> {
        let page_id = allocate_table_leaf_page(&mut self.page_accessor, &self.page_manager)?;
        self.page_ids.push(page_id);

        Ok(page_id)
    }
}

impl<A, P> AccessMethod for HeapAccessMethod<A, P>
where
    A: PageAccessor,
    P: PageManager,
{
    fn insert(&mut self, record: &[u8]) -> AccessResult<RecordId> {
        let page_id = match self.find_writable_page_id(record)? {
            Some(page_id) => page_id,
            None => self.allocate_table_leaf_page()?,
        };

        insert_record(&mut self.page_accessor, &self.page_manager, page_id, record)
    }

    fn read(&self, record_id: RecordId) -> AccessResult<Vec<u8>> {
        read_record(&self.page_accessor, &self.page_manager, record_id)
    }

    fn delete(&mut self, record_id: RecordId) -> AccessResult<()> {
        delete_record(&mut self.page_accessor, &self.page_manager, record_id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::disk::{DEFAULT_PAGE_SIZE, PageId};
    use crate::page::{PageError, SlottedPageManager};
    use std::collections::HashMap;

    #[derive(Debug)]
    struct InMemoryPageAccessor {
        pages: HashMap<PageId, Vec<u8>>,
        next_page_id: PageId,
        page_size: usize,
    }

    impl InMemoryPageAccessor {
        fn new(page_size: usize) -> Self {
            Self {
                pages: HashMap::new(),
                next_page_id: 0,
                page_size,
            }
        }
    }

    impl PageAccessor for InMemoryPageAccessor {
        fn allocate_page(&mut self) -> AccessResult<PageId> {
            let page_id = self.next_page_id;
            self.next_page_id += 1;

            self.pages.insert(page_id, vec![0_u8; self.page_size]);

            Ok(page_id)
        }

        fn read_page(&self, page_id: PageId) -> AccessResult<Vec<u8>> {
            self.pages
                .get(&page_id)
                .cloned()
                .ok_or(AccessError::PageNotFound { page_id })
        }

        fn write_page(&mut self, page_id: PageId, page: &[u8]) -> AccessResult<()> {
            if !self.pages.contains_key(&page_id) {
                return Err(AccessError::PageNotFound { page_id });
            }

            self.pages.insert(page_id, page.to_vec());

            Ok(())
        }

        fn page_size(&self) -> usize {
            self.page_size
        }
    }

    fn new_heap_access_method() -> HeapAccessMethod<InMemoryPageAccessor, SlottedPageManager> {
        HeapAccessMethod::new(
            InMemoryPageAccessor::new(DEFAULT_PAGE_SIZE),
            SlottedPageManager::new(),
        )
    }

    #[test]
    fn insert_stores_record_and_returns_record_id() {
        let mut access_method = new_heap_access_method();

        let record_id = access_method
            .insert(b"hello")
            .expect("failed to insert record");

        assert_eq!(record_id.page_id(), 0);
        assert_eq!(record_id.slot_id(), 0);
        assert_eq!(access_method.page_ids(), &[0]);
    }

    #[test]
    fn read_returns_inserted_record() {
        let mut access_method = new_heap_access_method();

        let record_id = access_method
            .insert(b"hello")
            .expect("failed to insert record");

        let record = access_method
            .read(record_id)
            .expect("failed to read record");

        assert_eq!(record, b"hello");
    }

    #[test]
    fn insert_multiple_records_into_same_page() {
        let mut access_method = new_heap_access_method();

        let first_record_id = access_method
            .insert(b"first")
            .expect("failed to insert first record");

        let second_record_id = access_method
            .insert(b"second")
            .expect("failed to insert second record");

        assert_eq!(first_record_id.page_id(), second_record_id.page_id());
        assert_ne!(first_record_id.slot_id(), second_record_id.slot_id());

        assert_eq!(
            access_method
                .read(first_record_id)
                .expect("failed to read first record"),
            b"first"
        );

        assert_eq!(
            access_method
                .read(second_record_id)
                .expect("failed to read second record"),
            b"second"
        );
    }

    #[test]
    fn delete_marks_record_as_deleted() {
        let mut access_method = new_heap_access_method();

        let record_id = access_method
            .insert(b"hello")
            .expect("failed to insert record");

        access_method
            .delete(record_id)
            .expect("failed to delete record");

        let result = access_method.read(record_id);

        assert!(matches!(
            result,
            Err(AccessError::Page(PageError::DeletedSlot { slot_id: 0 }))
        ));
    }

    #[test]
    fn read_returns_page_not_found_when_page_does_not_exist() {
        let access_method = new_heap_access_method();
        let record_id = RecordId::new(999, 0);

        let result = access_method.read(record_id);

        assert!(matches!(
            result,
            Err(AccessError::PageNotFound { page_id: 999 })
        ));
    }

    #[test]
    fn insert_allocates_new_page_when_current_page_has_no_space() {
        let mut access_method =
            HeapAccessMethod::new(InMemoryPageAccessor::new(64), SlottedPageManager::new());

        access_method
            .insert(&[1_u8; 20])
            .expect("failed to insert first record");

        access_method
            .insert(&[2_u8; 20])
            .expect("failed to insert second record");

        assert!(access_method.page_ids().len() >= 2);
    }

    #[test]
    fn scan_returns_record_ids_and_skips_deleted_records() {
        let mut access_method = new_heap_access_method();
        let deleted_record_id = access_method
            .insert(b"deleted")
            .expect("failed to insert deleted record");
        let retained_record_id = access_method
            .insert(b"retained")
            .expect("failed to insert retained record");
        access_method
            .delete(deleted_record_id)
            .expect("failed to delete record");

        let records = access_method
            .scan()
            .collect::<AccessResult<Vec<_>>>()
            .expect("failed to scan heap");

        assert_eq!(records, vec![(retained_record_id, b"retained".to_vec())]);
    }
}
