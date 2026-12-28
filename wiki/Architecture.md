# Architecture

This document describes the architecture of the Rust-based blog engine.

## System Diagram

```
┌──────────────────┐     HTTP      ┌──────────────────┐
│   Browser (WASM) │ ◄───────────► │   Axum Server    │
│     (Leptos)     │               │ (with Leptos SSR)│
└──────────────────┘               └──────────────────┘
                                           │
                                           │ SurrealDB
                                           ▼
                                 ┌──────────────────┐
                                 │  SurrealDB 3.x   │
                                 │    (Database)    │
                                 └──────────────────┘
```

## Core Components

### 1. Frontend (Leptos + WASM)

-   **Location**: `app/` and `frontend/`
-   **Role**: Renders the UI in the browser via WebAssembly. It handles client-side routing, interactivity, and hydrates initial server-rendered HTML.
-   **Key Crates**: `leptos`, `leptos_router`.

### 2. Backend (Axum)

-   **Location**: `server/`
-   **Role**: An Axum web server that handles all incoming HTTP requests. It serves static assets, provides an API, and performs server-side rendering of the initial page load.
-   **Key Crates**: `axum`, `tokio`, `surrealdb`.

### 3. Database (SurrealDB)

-   **Location**: `migrations/` contains schema definitions.
-   **Role**: A SurrealDB instance for data persistence (posts, comments, etc.). The schema is managed through `.surql` migration files, leveraging its flexible data model, built-in access controls, and live query features.

## Architectural Decisions

### Monolithic Architecture with Full-Stack Rust

A monolithic, full-stack Rust application was chosen over a separate frontend and backend for three main reasons:
-   **End-to-End Type Safety**: Shared data structures (e.g., the `Post` struct) across the database, backend, and frontend eliminate API contract drift, a problem encountered with the previous Node.js/React architecture.
-   **Simplified Toolchain**: The entire project is managed with Cargo, avoiding the complexity of coordinating multiple package managers like `npm` and `cargo`.
-   **Performance**: Server-side rendering with Leptos provides a fast initial page load (~200ms First Contentful Paint) and a hydrated client bundle (~1.6 MB gzipped WASM).

### SurrealDB for Data Persistence

SurrealDB was selected over traditional databases like PostgreSQL due to its modern feature set.
-   **Integrated Real-Time Queries**: Live queries are a built-in feature, eliminating the need for a separate WebSocket or messaging system for features like real-time notifications.
-   **Embedded Row-Level Security**: The database's native permission system simplifies authorization logic in the application layer.
-   **Matured Platform**: SurrealDB has moved from pre-release alphas to stable `3.x` releases, reducing the operational risk that existed when this project first adopted it.

### Deterministic IDs for Activity Feeds

-   **ID Generation**: The system generates deterministic IDs for activity records from the post slug (e.g., `activity:post:<slug>`). The generation logic includes normalization to handle variations, such as removing redundant `-post-` tokens.
-   **Rationale**: This approach supports a downstream newsletter sync job that deduplicates updates by record ID. Stable, predictable IDs prevent duplicate announcements and allow integration tests to make reliable assertions.
-   **Flexibility**: Activities for new posts are created by the event in `migrations/0005_add_post_activity_event.surql`; manual backfills can still use custom `RecordId`s. The script at `scripts/backfill_activity_ids.sh` can be used to align older records with the new format.

### Activity Sync

`server/src/activity_sync.rs` copies outside activity into the `activity` table from background tasks, so pages never wait on another site.

| Source | Needs | Every | Stored |
|--------|-------|-------|--------|
| GitHub | `GITHUB_ACTIVITY_USER` | 15 min | Pull requests opened or merged, issues opened, releases, new or newly public repositories, and direct pushes to `main` or `master` |
| X | `X_USER_ID`, `X_BEARER_TOKEN` | 1 hour | Posts, without replies and reposts |

-   **No duplicates**: Record ids come from the source (`activity:github-<event id>`, `activity:x-<post id>`), and existing rows are never overwritten. The id prefix also tells pages where a row came from, so no extra column is needed.
-   **Public only**: GitHub is read from the public events feed even when a token is set. The feed holds at most 30 days and 300 events, of which the newest 100 are read.
-   **Deleting**: A synced row deleted from the database returns if the source still lists it.
-   **X cost**: X bills for each post read. The first sync reads 10 posts, and later ones ask only for posts newer than the last one stored.

### Testing Strategy

-   **Unit tests** live beside the code and need no network or database.
-   **Migration tests** (`tests/migration_core_tests.rs`) run the real `migrations/*.surql` files against an in-memory SurrealDB.
-   **Server integration tests** (`server/tests/server_integration_tests.rs`) start the server binary and a temporary SurrealDB on free ports and make HTTP requests.

`make test` runs all three, and so does `rust.yml` on pull requests.

## Performance

Performance is a key consideration. The following optimizations have been implemented.

### Frontend

-   **Code Splitting**: Route-specific components are loaded on demand. For example, the logic for the contact form is only fetched when a user navigates to the `/contact` page.
-   **CSS Purging**: Unused CSS rules are removed from the final bundle by TailwindCSS, reducing its size.
-   **CSS Content Hashing**: When `LEPTOS_HASH_FILES` is enabled, the CSS filename includes a content hash (e.g., `blog.<hash>.css`), allowing aggressive browser caching while ensuring updates are served immediately.
-   **Asset Optimization**: Images are converted to modern formats like WebP and served with efficient cache policies.

### Backend

-   **Connection Pooling**: The server maintains a pool of database connections to avoid the latency of establishing a new connection for each request.
-   **Asynchronous I/O**: The entire backend is built on the `tokio` asynchronous runtime, allowing the server to handle many concurrent users efficiently.

### Database

Indexes for the common access patterns, such as looking up a post by slug, are defined in `migrations/0002_add_indexes.surql`.
