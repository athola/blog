# Tests

| Suite | Location | Needs | Run |
|---|---|---|---|
| Unit | beside the code in each crate | nothing | `cargo test --workspace --exclude frontend --lib --bins` |
| Migrations | `tests/migration_core_tests.rs` | nothing (in-memory SurrealDB) | `make test-migrations` |
| Server | `server/tests/server_integration_tests.rs` | `surreal` 4 on `PATH` | `make test-server-integration` |

`make test` builds the frontend assets and runs everything.

Always build the server on its own (`-p server`). In a `--workspace` build
`frontend` also enables `leptos/hydrate` in the server binary, which then panics
while rendering.

The migration suite applies the real files in `migrations/`, so a change to a
migration is tested as it will be deployed.

The server suite starts the `server` binary and its own `surreal` process on
free ports, so it does not touch a running development database. It
fails without the `surreal` CLI or with an old one. To leave it out on your own
machine, set `SKIP_SERVER_TESTS`. The asset test
is skipped when `target/site/pkg` has not been built, unless `REQUIRE_SITE_BUILD`
is set, as it is in CI.

## The built image

`scripts/test_image.sh IMAGE` starts a Docker image against a fresh, migrated
database, checks its pages and assets, and then runs `scripts/browser_test.mjs`
to see that the pages work in a real browser. CI runs it on every pull request.
It needs Docker, Node 22 and Chrome.
