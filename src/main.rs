use mini_rdbms_rs::access::{BufferPoolPageAccessor, HeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::cli::client::{Client, PipelineSqlProcessor, RunnableClient, StdioReplIo};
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

type AppDiskManager = StorageDiskManager<FileStorage>;
type AppBufferManager = LruBufferManager<AppDiskManager>;
type AppPageAccessor = BufferPoolPageAccessor<AppBufferManager>;
type AppAccessMethod = HeapAccessMethod<AppPageAccessor, SlottedPageManager>;
type AppExecutor = AccessMethodExecutor<AppAccessMethod>;
type AppPlanner = QueryPlanner<RuleBasedOptimizer>;
type AppProcessor = PipelineSqlProcessor<SubsetSqlParser, AppPlanner, AppExecutor>;
type AppClient = Client<AppProcessor, StdioReplIo>;

trait ClientFactory {
    type Client: RunnableClient + 'static;

    fn build_client(&self) -> Result<Self::Client, Box<dyn Error>>;
}

struct DefaultClientFactory {
    database_path: &'static str,
    page_size: usize,
    buffer_pool_capacity: usize,
}

impl DefaultClientFactory {
    fn new(database_path: &'static str, page_size: usize, buffer_pool_capacity: usize) -> Self {
        Self {
            database_path,
            page_size,
            buffer_pool_capacity,
        }
    }
}

impl ClientFactory for DefaultClientFactory {
    type Client = AppClient;

    fn build_client(&self) -> Result<Self::Client, Box<dyn Error>> {
        let storage = FileStorage::open(self.database_path)?;
        let disk_manager = StorageDiskManager::with_page_size(storage, self.page_size)?;
        let page_ids = (0..disk_manager.page_count()?).collect::<Vec<_>>();

        let buffer_manager = LruBufferManager::new(disk_manager, self.buffer_pool_capacity)?;
        let page_accessor = BufferPoolPageAccessor::new(buffer_manager, self.page_size);
        let access_method =
            HeapAccessMethod::with_pages(page_accessor, SlottedPageManager::new(), page_ids);

        let parser = SubsetSqlParser::new();
        let planner = QueryPlanner::new(RuleBasedOptimizer);
        let executor = AccessMethodExecutor::new(access_method);
        let io = StdioReplIo::new();

        Ok(Client::new(parser, planner, executor, io))
    }
}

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
    let factory = DefaultClientFactory::new(
        DEFAULT_DATABASE_PATH,
        DEFAULT_PAGE_SIZE,
        DEFAULT_BUFFER_POOL_CAPACITY,
    );

    run_with_factory(&factory)
}

fn run_with_factory<F>(factory: &F) -> Result<(), Box<dyn Error>>
where
    F: ClientFactory,
{
    let mut client: Box<dyn RunnableClient> = Box::new(factory.build_client()?);
    client.run()?;

    Ok(())
}
