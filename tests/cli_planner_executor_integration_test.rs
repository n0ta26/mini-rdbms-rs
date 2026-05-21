use mini_rdbms_rs::access::{BufferPoolPageAccessor, HeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::cli::executor::{AccessMethodExecutor, ExecutionOutput, Executor};
use mini_rdbms_rs::cli::parser::{
    DeleteStatement, FilterExpression, InsertStatement, RecordIdLiteral, SelectStatement, Statement,
};
use mini_rdbms_rs::cli::planner::{Planner, QueryPlanner, RuleBasedOptimizer};
use mini_rdbms_rs::disk::{PageId, StorageDiskManager};
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;
use std::path::Path;

type TestDiskManager = StorageDiskManager<FileStorage>;
type TestBufferManager = LruBufferManager<TestDiskManager>;
type TestAccessMethod =
    HeapAccessMethod<BufferPoolPageAccessor<TestBufferManager>, SlottedPageManager>;
type TestExecutor = AccessMethodExecutor<TestAccessMethod>;

fn create_executor(
    path: &Path,
    page_size: usize,
    capacity: usize,
    page_ids: Vec<PageId>,
) -> TestExecutor {
    let storage = FileStorage::open(path).expect("failed to open file storage");
    let disk_manager = StorageDiskManager::with_page_size(storage, page_size)
        .expect("failed to create disk manager");
    let buffer_manager =
        LruBufferManager::new(disk_manager, capacity).expect("failed to create buffer manager");
    let page_accessor = BufferPoolPageAccessor::new(buffer_manager, page_size);
    let access_method =
        HeapAccessMethod::with_pages(page_accessor, SlottedPageManager::new(), page_ids);

    AccessMethodExecutor::new(access_method)
}

#[test]
fn planner_and_executor_execute_insert_select_delete_pipeline() {
    let planner = QueryPlanner::new(RuleBasedOptimizer);
    let test_file = TestFile::new("planner_and_executor_execute_insert_select_delete_pipeline");
    let mut executor = create_executor(test_file.path(), 256, 8, vec![]);

    let insert_plan = planner
        .plan(Statement::Insert(InsertStatement {
            record: b"planner-pipeline".to_vec(),
        }))
        .expect("failed to plan insert statement");

    let inserted = executor
        .execute(insert_plan)
        .expect("failed to execute insert plan");

    let record_id = match inserted {
        ExecutionOutput::Inserted { record_id } => record_id,
        _ => panic!("expected inserted output"),
    };

    let select_plan = planner
        .plan(Statement::Select(SelectStatement {
            filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(
                record_id.page_id(),
                u64::from(record_id.slot_id()),
            )),
        }))
        .expect("failed to plan select statement");

    let selected = executor
        .execute(select_plan)
        .expect("failed to execute select plan");

    assert_eq!(
        selected,
        ExecutionOutput::Selected {
            record: b"planner-pipeline".to_vec(),
        }
    );

    let delete_plan = planner
        .plan(Statement::Delete(DeleteStatement {
            filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(
                record_id.page_id(),
                u64::from(record_id.slot_id()),
            )),
        }))
        .expect("failed to plan delete statement");

    let deleted = executor
        .execute(delete_plan)
        .expect("failed to execute delete plan");

    assert_eq!(deleted, ExecutionOutput::Deleted { affected_rows: 1 });
}

#[test]
fn planner_short_circuits_unsatisfiable_delete_filter() {
    let planner = QueryPlanner::new(RuleBasedOptimizer);
    let test_file = TestFile::new("planner_short_circuits_unsatisfiable_delete_filter");
    let mut executor = create_executor(test_file.path(), 256, 8, vec![]);

    let insert_plan = planner
        .plan(Statement::Insert(InsertStatement {
            record: b"keep-me".to_vec(),
        }))
        .expect("failed to plan insert statement");

    let inserted = executor
        .execute(insert_plan)
        .expect("failed to execute insert plan");

    let record_id = match inserted {
        ExecutionOutput::Inserted { record_id } => record_id,
        _ => panic!("expected inserted output"),
    };

    let delete_plan = planner
        .plan(Statement::Delete(DeleteStatement {
            filter: FilterExpression::And(vec![
                FilterExpression::RecordIdEquals(RecordIdLiteral::new(
                    record_id.page_id(),
                    u64::from(record_id.slot_id()),
                )),
                FilterExpression::AlwaysFalse,
            ]),
        }))
        .expect("failed to plan delete statement");

    let delete_result = executor
        .execute(delete_plan)
        .expect("failed to execute delete plan");

    assert_eq!(delete_result, ExecutionOutput::NoOp);

    let select_plan = planner
        .plan(Statement::Select(SelectStatement {
            filter: FilterExpression::RecordIdEquals(RecordIdLiteral::new(
                record_id.page_id(),
                u64::from(record_id.slot_id()),
            )),
        }))
        .expect("failed to plan select statement");

    let selected = executor
        .execute(select_plan)
        .expect("failed to execute select plan");

    assert_eq!(
        selected,
        ExecutionOutput::Selected {
            record: b"keep-me".to_vec(),
        }
    );
}
