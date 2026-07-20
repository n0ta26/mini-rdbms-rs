# mini-rdbms-rs

`mini-rdbms-rs` is a small relational database management system written in Rust. It is an educational project for learning how SQL processing, catalogs, query execution, buffer management, pages, and persistent storage fit together inside an RDBMS.

The project implements an interactive SQL client and persists both table rows and catalog metadata. It is intentionally small and is not intended for production use.

## Features

- Interactive SQL REPL
- A focused SQL subset for creating tables and inserting, selecting, and deleting rows
- Typed columns with `INT64`, `BOOL`, `TEXT`, and `BYTES`
- Schema binding, type checking, logical planning, rule-based optimization, and execution
- Heap-organized table storage backed by fixed-size slotted pages
- LRU buffer management
- Persistent user data and system catalog files
- Unit, integration, and documentation tests run by CI

## Architecture

SQL entered in the CLI passes through the complete query pipeline before reaching storage:

```text
Interactive CLI
      |
      v
Lexer / SQL Parser
      |
      v
Binder / Type Checker <---- System Catalog
      |
      v
Logical Planner / Optimizer
      |
      v
Executor
      |
      v
Relation / Heap Access Method
      |
      v
LRU Buffer Manager
      |
      v
Slotted Pages / File Storage
```

The implementation was developed from the storage layer upward so that the responsibilities and dependencies of each layer remain explicit.

## Quick Start

### Prerequisites

- A current stable Rust toolchain with Cargo
- Git, if you are cloning the repository

Clone the repository and start the CLI:

```bash
git clone https://github.com/n0ta26/mini-rdbms-rs.git
cd mini-rdbms-rs
cargo run
```

The prompt appears when the database is ready:

```text
mini-rdbms>
```

Enter one SQL statement per line. A trailing semicolon is optional. Use `.exit`, `quit`, or end-of-file to close the client.

### Dev Container or Docker Compose

The repository includes a Dev Container configuration backed by Docker Compose. In Visual Studio Code, install the Dev Containers extension and reopen the repository in the container.

You can also run the application directly with Docker Compose:

```bash
docker compose run --rm app cargo run
```

## Development

Run the same checks used by CI from the repository root:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

The integration tests cover the SQL pipeline through persistent storage, including reopening the database and catalog.

## Project Layout

```text
src/
├── access/    # Heap and relation access methods
├── buffer/    # Buffer frames and LRU buffer manager
├── catalog/   # Schemas and persistent system catalog
├── cli/       # REPL, parser, binder, planner, optimizer, and executor
├── disk/      # Page-oriented disk manager
├── page/      # Slotted-page implementation
└── storage/   # File storage and typed row encoding
```

## License

This project is licensed under the [MIT License](LICENSE).
