use mini_rdbms_rs::access::{BufferPoolPageAccessor, HeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::cli::client::{Client, StdioReplIo};
use mini_rdbms_rs::cli::executor::AccessMethodExecutor;
use mini_rdbms_rs::cli::optimizer::RuleBasedOptimizer;
use mini_rdbms_rs::cli::parser::SubsetSqlParser;
use mini_rdbms_rs::cli::planner::QueryPlanner;
use mini_rdbms_rs::disk::{DEFAULT_PAGE_SIZE, DiskManager, StorageDiskManager};
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use std::error::Error;
use std::process::ExitCode;

const DEFAULT_DATABASE_PATH: &str = "mini-rdbms.db";
const DEFAULT_BUFFER_POOL_CAPACITY: usize = 32;

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("fatal: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let storage = FileStorage::open(DEFAULT_DATABASE_PATH)?;
    let disk_manager = StorageDiskManager::with_page_size(storage, DEFAULT_PAGE_SIZE)?;
    let page_ids = (0..disk_manager.page_count()?).collect::<Vec<_>>();

    let buffer_manager = LruBufferManager::new(disk_manager, DEFAULT_BUFFER_POOL_CAPACITY)?;
    let page_accessor = BufferPoolPageAccessor::new(buffer_manager, DEFAULT_PAGE_SIZE);
    let access_method =
        HeapAccessMethod::with_pages(page_accessor, SlottedPageManager::new(), page_ids);

    let parser = SubsetSqlParser::new();
    let planner = QueryPlanner::new(RuleBasedOptimizer);
    let executor = AccessMethodExecutor::new(access_method);
    let io = StdioReplIo::new();

    let mut client = Client::new(parser, planner, executor, io);
    client.run()?;

    Ok(())
}
