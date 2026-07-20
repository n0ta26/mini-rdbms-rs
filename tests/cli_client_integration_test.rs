use mini_rdbms_rs::access::{BufferPoolPageAccessor, HeapAccessMethod, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::SystemCatalogStore;
use mini_rdbms_rs::cli::client::{Client, PipelineSqlProcessor, RelationSqlProcessor, ReplIo};
use mini_rdbms_rs::cli::executor::AccessMethodExecutor;
use mini_rdbms_rs::cli::optimizer::RuleBasedOptimizer;
use mini_rdbms_rs::cli::parser::SubsetSqlParser;
use mini_rdbms_rs::cli::planner::{QueryPlanner, RelationQueryPlanner};
use mini_rdbms_rs::disk::{PageId, StorageDiskManager};
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use mini_rdbms_rs::util::TestFile;
use std::collections::VecDeque;
use std::io;
use std::path::Path;

type TestDiskManager = StorageDiskManager<FileStorage>;
type TestBufferManager = LruBufferManager<TestDiskManager>;
type TestAccessMethod =
    HeapAccessMethod<BufferPoolPageAccessor<TestBufferManager>, SlottedPageManager>;
type TestExecutor = AccessMethodExecutor<TestAccessMethod>;
type TestPlanner = QueryPlanner<RuleBasedOptimizer>;
type TestProcessor = PipelineSqlProcessor<SubsetSqlParser, TestPlanner, TestExecutor>;
type TestClient = Client<TestProcessor, ScriptedIo>;
type TestCatalog = SystemCatalogStore<FileStorage>;
type TestRelationAccessMethod = RelationHeapAccessMethod<
    BufferPoolPageAccessor<TestBufferManager>,
    SlottedPageManager,
    TestCatalog,
>;
type TestRelationExecutor = AccessMethodExecutor<TestRelationAccessMethod>;
type TestRelationPlanner = RelationQueryPlanner<RuleBasedOptimizer>;
type TestRelationProcessor =
    RelationSqlProcessor<SubsetSqlParser, TestRelationPlanner, TestRelationExecutor>;
type TestRelationClient = Client<TestRelationProcessor, ScriptedIo>;

#[derive(Default)]
struct ScriptedIo {
    inputs: VecDeque<String>,
    outputs: Vec<String>,
}

impl ScriptedIo {
    fn new(inputs: &[&str]) -> Self {
        Self {
            inputs: inputs.iter().map(|input| input.to_string()).collect(),
            outputs: Vec::new(),
        }
    }
}

impl ReplIo for ScriptedIo {
    fn write_prompt(&mut self, prompt: &str) -> io::Result<()> {
        self.outputs.push(prompt.to_string());
        Ok(())
    }

    fn write_line(&mut self, line: &str) -> io::Result<()> {
        self.outputs.push(line.to_string());
        Ok(())
    }

    fn read_line(&mut self) -> io::Result<Option<String>> {
        Ok(self.inputs.pop_front())
    }
}

fn create_client(
    path: &Path,
    page_size: usize,
    capacity: usize,
    page_ids: Vec<PageId>,
    inputs: &[&str],
) -> TestClient {
    let storage = FileStorage::open(path).expect("failed to open file storage");
    let disk_manager = StorageDiskManager::with_page_size(storage, page_size)
        .expect("failed to create disk manager");
    let buffer_manager =
        LruBufferManager::new(disk_manager, capacity).expect("failed to create buffer manager");
    let page_accessor = BufferPoolPageAccessor::new(buffer_manager, page_size);
    let access_method =
        HeapAccessMethod::with_pages(page_accessor, SlottedPageManager::new(), page_ids);

    let parser = SubsetSqlParser::new();
    let planner = QueryPlanner::new(RuleBasedOptimizer);
    let executor = AccessMethodExecutor::new(access_method);
    let io = ScriptedIo::new(inputs);

    Client::new(parser, planner, executor, io)
}

fn create_relation_client(
    user_path: &Path,
    catalog_path: &Path,
    page_size: usize,
    capacity: usize,
    inputs: &[&str],
) -> TestRelationClient {
    let storage = FileStorage::open(user_path).expect("failed to open user storage");
    let disk_manager = StorageDiskManager::with_page_size(storage, page_size)
        .expect("failed to create disk manager");
    let buffer_manager =
        LruBufferManager::new(disk_manager, capacity).expect("failed to create buffer manager");
    let page_accessor = BufferPoolPageAccessor::new(buffer_manager, page_size);
    let catalog_storage = FileStorage::open(catalog_path).expect("failed to open catalog storage");
    let catalog = SystemCatalogStore::open(catalog_storage).expect("failed to open system catalog");
    let access_method =
        RelationHeapAccessMethod::new(page_accessor, SlottedPageManager::new(), catalog);

    let processor = RelationSqlProcessor::new(
        SubsetSqlParser::new(),
        RelationQueryPlanner::new(RuleBasedOptimizer),
        AccessMethodExecutor::new(access_method),
    );

    Client::with_processor(processor, ScriptedIo::new(inputs))
}

#[test]
fn repl_executes_insert_select_delete_and_exit() {
    let test_file = TestFile::new("repl_executes_insert_select_delete_and_exit");
    let mut client = create_client(
        test_file.path(),
        256,
        8,
        vec![],
        &[
            "INSERT VALUES ('hello')",
            "SELECT WHERE RECORD_ID = (0, 0)",
            "DELETE WHERE RECORD_ID = (0, 0)",
            ".exit",
        ],
    );

    client.run().expect("failed to run client");
    let io = client.into_io();

    assert_eq!(
        io.outputs,
        vec![
            "mini-rdbms> ",
            "OK: inserted record_id=(0, 0)",
            "mini-rdbms> ",
            "OK: selected record='hello'",
            "mini-rdbms> ",
            "OK: deleted affected_rows=1",
            "mini-rdbms> ",
            "bye.",
        ]
    );
}

#[test]
fn repl_continues_after_parse_plan_and_execute_errors() {
    let test_file = TestFile::new("repl_continues_after_parse_plan_and_execute_errors");
    let mut client = create_client(
        test_file.path(),
        256,
        8,
        vec![],
        &[
            "SELECT",
            "SELECT WHERE RECORD_ID = (0, 70000)",
            "SELECT WHERE RECORD_ID = (999, 0)",
            "INSERT VALUES ('ok')",
            "quit",
        ],
    );

    client.run().expect("failed to run client");
    let io = client.into_io();

    assert_eq!(io.outputs[0], "mini-rdbms> ");
    assert!(io.outputs[1].starts_with("Parse error:"));
    assert_eq!(io.outputs[2], "mini-rdbms> ");
    assert_eq!(
        io.outputs[3],
        "Plan error: invalid record_id literal (0, 70000)"
    );
    assert_eq!(io.outputs[4], "mini-rdbms> ");
    assert!(io.outputs[5].starts_with("Execution error:"));
    assert_eq!(io.outputs[6], "mini-rdbms> ");
    assert_eq!(io.outputs[7], "OK: inserted record_id=(0, 0)");
    assert_eq!(io.outputs[8], "mini-rdbms> ");
    assert_eq!(io.outputs[9], "bye.");
}

#[test]
fn repl_runs_column_workflow_and_restores_filtered_rows_after_restart() {
    let user_file = TestFile::new("repl_column_workflow_user_storage");
    let catalog_file = TestFile::new("repl_column_workflow_catalog_storage");

    {
        let mut client = create_relation_client(
            user_file.path(),
            catalog_file.path(),
            256,
            8,
            &[
                "CREATE TABLE accounts (id INT64 NOT NULL, name TEXT NOT NULL, enabled BOOL NOT NULL)",
                "INSERT INTO accounts VALUES (1, 'Alice', TRUE)",
                "INSERT INTO accounts VALUES (2, 'Bob', FALSE)",
                "INSERT INTO accounts VALUES (3, 'Carol', TRUE)",
                "SELECT name, id FROM accounts WHERE enabled = TRUE",
                "DELETE FROM accounts WHERE enabled = FALSE",
                ".exit",
            ],
        );

        client.run().expect("failed to run initial client");
        let io = client.into_io();

        assert_eq!(
            io.outputs,
            vec![
                "mini-rdbms> ",
                "OK: created table_id=1",
                "mini-rdbms> ",
                "OK: inserted record_id=(0, 0)",
                "mini-rdbms> ",
                "OK: inserted record_id=(0, 1)",
                "mini-rdbms> ",
                "OK: inserted record_id=(0, 2)",
                "mini-rdbms> ",
                "OK: selected columns=[name, id] rows=[['Alice', 1], ['Carol', 3]]",
                "mini-rdbms> ",
                "OK: deleted affected_rows=1",
                "mini-rdbms> ",
                "bye.",
            ]
        );
    }

    let mut reopened = create_relation_client(
        user_file.path(),
        catalog_file.path(),
        256,
        8,
        &[
            "SELECT id, name FROM accounts WHERE enabled = TRUE",
            "SELECT id FROM accounts WHERE enabled = FALSE",
            "quit",
        ],
    );

    reopened.run().expect("failed to run reopened client");
    let io = reopened.into_io();

    assert_eq!(
        io.outputs,
        vec![
            "mini-rdbms> ",
            "OK: selected columns=[id, name] rows=[[1, 'Alice'], [3, 'Carol']]",
            "mini-rdbms> ",
            "OK: selected columns=[id] rows=[]",
            "mini-rdbms> ",
            "bye.",
        ]
    );
}
