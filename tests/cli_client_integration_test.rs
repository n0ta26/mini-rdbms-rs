use mini_rdbms_rs::access::{BufferPoolPageAccessor, HeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::cli::client::{Client, PipelineSqlProcessor, ReplIo};
use mini_rdbms_rs::cli::executor::AccessMethodExecutor;
use mini_rdbms_rs::cli::optimizer::RuleBasedOptimizer;
use mini_rdbms_rs::cli::parser::SubsetSqlParser;
use mini_rdbms_rs::cli::planner::QueryPlanner;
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
