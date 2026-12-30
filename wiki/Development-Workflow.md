# Development Workflow

Follow the [Quick Start](../README.md#quick-start) first. Then `make watch`
starts the database, the server and live reload at `http://127.0.0.1:3007`.

`make help` lists every target. These are the ones you need most:

| Command | What it does |
|---------|--------------|
| `make test` | Every test. The server suite needs SurrealDB 4.x and is skipped without it. |
| `make test-migrations` | The migrations only |
| `make test-server-integration` | The server suite only |
| `make test-coverage-html` | Coverage report in `test-results/coverage/html` |
| `make lint` | Clippy, with warnings as errors |
| `make precommit` | The checks of the pre-commit hook. Changes no files. |
| `make validate` | Everything, plus an optimized build and coverage. Takes long. |

`make githooks` installs the pre-commit hook.

## Database

-   **`make start-db`** starts SurrealDB if nothing answers at `SURREAL_HOST`, and applies the migrations. Existing data is kept.
-   **`make stop-db`** stops the server that `start-db` started, and no other.
-   **`make reset-db`** deletes `rustblog.db` and starts again.

To change the schema, add a file to `migrations/` with the next number. Every
file must be safe to run twice, because `scripts/apply_migrations.sh` always
applies all of them. Add a test to `tests/migration_core_tests.rs`.

## CI

[`.github/workflows/README.md`](../.github/workflows/README.md) lists the
workflows. They do not stop a deployment: DigitalOcean deploys every push to
`master`.

## Troubleshooting

-   **`make start-db` says the version is wrong**: run `make install-surrealdb`. It installs into `~/.surrealdb`, where the make targets look first.
-   **SurrealDB cannot read `rustblog.db`**: it was made by another version. `make reset-db` starts with an empty database.
-   **Pages have no styling**: run `cargo leptos build`. The server links to files that this command writes.
