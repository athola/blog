# Architecture

## System Diagram

```
┌──────────────────┐   HTTPS    ┌──────────────────┐
│     Browser      │ ◄────────► │   Axum server    │
│  (Leptos, WASM)  │            │   (Leptos SSR)   │
└──────────────────┘            └──────────────────┘
                                         │ WebSocket (TLS)
                                         ▼
                                ┌──────────────────┐
                                │      Caddy       │
                                │  SurrealDB 3.x   │
                                └──────────────────┘
```

## Crates

| Crate | What it does |
|-------|--------------|
| `app` | Pages, components, the queries behind them and the `/api` functions. Compiled twice: into the server, and into the browser bundle. |
| `frontend` | Starts `app` in the browser. |
| `server` | The Axum server. See below. |
| `markdown` | Turns Markdown into HTML, with highlighted code and KaTeX math. |
| `shared_utils` | Retries, and escaping text for HTML. |

The server is split by task:

| File in `server/src` | What it does |
|----------------------|--------------|
| `main.rs` | Starts everything and stops cleanly on a termination signal |
| `config.rs` | Reads the settings and reports what is wrong with them |
| `database.rs` | Connects, signs in and replaces a dead connection |
| `router.rs` | Every route, and the order of the layers around them |
| `feeds.rs` | RSS, Atom, the sitemap, `/random` and raw Markdown |
| `security.rs` | Security headers and the rate limit |
| `redirect.rs` | Sends `www.` to the main address |
| `activity_sync.rs` | Copies GitHub and X activity into the database |

## Starting up and staying up

The server listens at once. `/health` answers from the start; every other
address answers 503 with `Retry-After` until the database is connected and
signed in. `/ready` does the same, so App Platform sends visitors to a new
instance only when it can show pages.

One SurrealDB client is shared by all requests. It checks the connection every
30 seconds and opens a new one after three failures in a row.

Reads are retried when the failure looks temporary. A write is not repeated
blindly: a new note gets its id before the first attempt, so a retry cannot
store it twice.

## Decisions

### One Rust application

The database rows, the API and the pages share their types, so a changed field is
a compile error and not a bug in the browser. The application builds with Cargo
alone; Node.js is only used to lint Markdown.

### SurrealDB

The schema is in `migrations/`, applied in numeric order. Events in it give
a new post its slug, keep its reading time and edit date up to date, and announce
it on `/notes`. A slug stays when the title changes, so links keep working.

The site signs in with full rights, so table permissions do not protect against
a mistake in the application. Every query for posts must ask for
`is_published = true` itself.

### Activity Sync

`server/src/activity_sync.rs` copies outside activity into the `activity` table
from background tasks, so pages never wait on another site.

| Source | Needs | Every | Stored |
|--------|-------|-------|--------|
| GitHub | `GITHUB_ACTIVITY_USER` | 15 min | Pull requests opened or merged, issues opened, releases, new or newly public repositories, and direct pushes to `main` or `master` |
| X | `X_USER_ID`, `X_BEARER_TOKEN` | 1 hour | Posts, without replies and reposts |

-   **No duplicates**: Record ids come from the source (`activity:github-<event id>`, `activity:x-<post id>`), and existing rows are never overwritten. The id prefix also tells pages where a row came from. Notes that announce a post get random ids.
-   **Public only**: GitHub is read from the public events feed even when a token is set. The feed holds at most 30 days and 300 events, of which the newest 100 are read.
-   **Deleting**: A deleted GitHub row returns after the next restart if the feed still lists it. A deleted X row returns only if it was the newest.
-   **X cost**: X bills for each post read. The first sync reads 10 posts, and later ones ask only for posts newer than the last one stored.

## Files and caching

`cargo leptos build --release` writes one WASM bundle, one script and one
stylesheet, each with a hash of its content in the name. The server compresses
them when a browser asks for it. Fonts are cached for a month and feeds for five
minutes.

`LEPTOS_HASH_FILES` overrides `hash-files` in `Cargo.toml` when building and when
running. If the two differ, pages link to files that do not exist.

## Tests

[`tests/README.md`](../tests/README.md) lists the suites and how to run them.
