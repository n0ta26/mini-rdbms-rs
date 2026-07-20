use mini_rdbms_rs::access::{BufferPoolPageAccessor, RelationHeapAccessMethod};
use mini_rdbms_rs::buffer::LruBufferManager;
use mini_rdbms_rs::catalog::SystemCatalogStore;
use mini_rdbms_rs::cli::client::{Client, RelationSqlProcessor, RunnableClient, StdioReplIo};
use mini_rdbms_rs::cli::executor::AccessMethodExecutor;
use mini_rdbms_rs::cli::optimizer::RuleBasedOptimizer;
use mini_rdbms_rs::cli::parser::SubsetSqlParser;
use mini_rdbms_rs::cli::planner::RelationQueryPlanner;
use mini_rdbms_rs::disk::{DEFAULT_PAGE_SIZE, StorageDiskManager};
use mini_rdbms_rs::page::SlottedPageManager;
use mini_rdbms_rs::storage::FileStorage;
use std::error::Error;
use std::process::ExitCode;

const DEFAULT_DATABASE_PATH: &str = "mini-rdbms.db";
const DEFAULT_CATALOG_PATH: &str = "mini-rdbms.catalog";
const DEFAULT_BUFFER_POOL_CAPACITY: usize = 32;

type AppDiskManager = StorageDiskManager<FileStorage>;
type AppBufferManager = LruBufferManager<AppDiskManager>;
type AppPageAccessor = BufferPoolPageAccessor<AppBufferManager>;
type AppCatalog = SystemCatalogStore<FileStorage>;
type AppAccessMethod = RelationHeapAccessMethod<AppPageAccessor, SlottedPageManager, AppCatalog>;
type AppExecutor = AccessMethodExecutor<AppAccessMethod>;
type AppPlanner = RelationQueryPlanner<RuleBasedOptimizer>;
type AppProcessor = RelationSqlProcessor<SubsetSqlParser, AppPlanner, AppExecutor>;
type AppClient = Client<AppProcessor, StdioReplIo>;

trait ClientFactory {
    type Client: RunnableClient + 'static;

    fn build_client(&self) -> Result<Self::Client, Box<dyn Error>>;
}

struct DefaultClientFactory {
    database_path: &'static str,
    catalog_path: &'static str,
    page_size: usize,
    buffer_pool_capacity: usize,
}

impl DefaultClientFactory {
    fn new(
        database_path: &'static str,
        catalog_path: &'static str,
        page_size: usize,
        buffer_pool_capacity: usize,
    ) -> Self {
        Self {
            database_path,
            catalog_path,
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
        let buffer_manager = LruBufferManager::new(disk_manager, self.buffer_pool_capacity)?;
        let page_accessor = BufferPoolPageAccessor::new(buffer_manager, self.page_size);
        let catalog_storage = FileStorage::open(self.catalog_path)?;
        let catalog = SystemCatalogStore::open(catalog_storage)?;
        let access_method =
            RelationHeapAccessMethod::new(page_accessor, SlottedPageManager::new(), catalog);

        let parser = SubsetSqlParser::new();
        let planner = RelationQueryPlanner::new(RuleBasedOptimizer);
        let executor = AccessMethodExecutor::new(access_method);
        let io = StdioReplIo::new();

        Ok(Client::with_processor(
            RelationSqlProcessor::new(parser, planner, executor),
            io,
        ))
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
        DEFAULT_CATALOG_PATH,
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
