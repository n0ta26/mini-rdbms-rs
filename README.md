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

## CLI Walkthrough

The following session creates a table, writes rows, filters and projects them, deletes one row, and exits:

```text
$ cargo run
mini-rdbms> CREATE TABLE accounts (id INT64 NOT NULL, name TEXT NOT NULL, enabled BOOL NOT NULL DEFAULT TRUE, note TEXT);
OK: created table_id=1
mini-rdbms> INSERT INTO accounts (id, name) VALUES (1, 'Alice');
OK: inserted record_id=(0, 0)
mini-rdbms> INSERT INTO accounts VALUES (2, 'Bob', FALSE, 'trial');
OK: inserted record_id=(0, 1)
mini-rdbms> SELECT name, id FROM accounts WHERE enabled = TRUE;
OK: selected columns=[name, id] rows=[['Alice', 1]]
mini-rdbms> DELETE FROM accounts WHERE enabled = FALSE;
OK: deleted affected_rows=1
mini-rdbms> SELECT id, name FROM accounts;
OK: selected columns=[id, name] rows=[[1, 'Alice']]
mini-rdbms> .exit
bye.
```

Rows and table definitions remain available after restarting the CLI from the same directory.

## Supported SQL

SQL keywords are case-insensitive. The CLI accepts number, single-quoted text, boolean (`TRUE` / `FALSE`), and `NULL` literals. Escape a single quote inside text by doubling it, for example `'O''Reilly'`.

### `CREATE TABLE`

```sql
CREATE TABLE table_name (
    column_name data_type [NOT NULL] [DEFAULT literal],
    ...
);
```

Columns are nullable unless `NOT NULL` is specified. Supported column types are:

| Type | Accepted CLI values |
| --- | --- |
| `INT64` | Non-negative integer literals within the signed 64-bit range |
| `BOOL` | `TRUE` or `FALSE` |
| `TEXT` | Single-quoted UTF-8 text |
| `BYTES` | The type can be declared, but byte literals are not currently accepted by the CLI |

`DEFAULT` accepts a literal compatible with the column type. `NULL` can be used only where the resulting value satisfies the column's nullability constraint.

### `INSERT INTO`

```sql
INSERT INTO table_name VALUES (literal, ...);
INSERT INTO table_name (column_name, ...) VALUES (literal, ...);
```

Without a column list, values correspond to all columns in schema order. With a column list, omitted columns use their declared default, or `NULL` when the column is nullable. Omitting a `NOT NULL` column that has no default is an error.

### `SELECT`

```sql
SELECT column_name, ... FROM table_name;
SELECT column_name, ... FROM table_name WHERE column_name = literal;
```

At least one projection column must be named explicitly; `SELECT *` is not supported. `WHERE` is optional and currently supports one equality predicate.

### `DELETE`

```sql
DELETE FROM table_name WHERE column_name = literal;
```

`WHERE` is required and currently supports one equality predicate. The result reports the number of deleted rows.

## Persistence

The CLI opens or creates two files in its current working directory:

| File | Contents |
| --- | --- |
| `mini-rdbms.db` | Table pages and row data |
| `mini-rdbms.catalog` | Table schemas and table storage metadata |

Keep the two files together when reusing or moving a database. To start with an empty database, run the CLI from a clean directory or remove both files only after confirming that their data is no longer needed.

The database and catalog paths, page size, and buffer pool capacity are currently fixed by the application rather than CLI options.

## Current Limitations

- Queries operate on one table at a time.
- Predicates are limited to one equality comparison; compound conditions and other comparison operators are not supported.
- Wildcard projections, joins, aggregation, grouping, ordering, and limits are not supported.
- `UPDATE`, `DROP TABLE`, indexes, transactions, concurrent access, and crash recovery are not implemented.
- The REPL reads one complete statement per line and does not support multi-line SQL input.
- SQL identifiers cannot be quoted.
- Byte literals are not exposed through the CLI, although `BYTES` exists in the storage and catalog type system.

## Development

Run the same checks used by CI from the repository root:

```bash
cargo fmt --all -- --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build
cargo test
```

The integration tests cover the SQL pipeline through persistent storage, including reopening the database and catalog.

## Releases

Pushing a tag in the `v<major>.<minor>.<patch>` format starts the GitHub Actions release workflow. The tag version must match the package version in `Cargo.toml`.

For example, after updating `Cargo.toml` to version `0.1.0` and merging the release commit into `main`:

```bash
git switch main
git pull --ff-only origin main
git tag -a v0.1.0 -m "Release v0.1.0"
git push origin v0.1.0
```

The workflow builds the tagged source with `cargo build --release --locked` for `x86_64-unknown-linux-gnu`, then creates a GitHub Release with generated release notes. The Release assets contain:

- `mini-rdbms-rs-<tag>-x86_64-unknown-linux-gnu.tar.gz`, including the executable, README, and license
- A matching `.sha256` checksum file

Verify and extract a downloaded release from the directory containing both files:

```bash
sha256sum --check mini-rdbms-rs-v0.1.0-x86_64-unknown-linux-gnu.tar.gz.sha256
tar -xzf mini-rdbms-rs-v0.1.0-x86_64-unknown-linux-gnu.tar.gz
```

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
