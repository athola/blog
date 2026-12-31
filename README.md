# Blog Engine

[![Build](https://github.com/athola/blog/actions/workflows/rust.yml/badge.svg)](https://github.com/athola/blog/actions/workflows/rust.yml)
[![Secrets Scan](https://github.com/athola/blog/actions/workflows/secrets-scan.yml/badge.svg)](https://github.com/athola/blog/actions/workflows/secrets-scan.yml)
[![License: AGPL-3.0](https://img.shields.io/badge/License-AGPL--3.0-blue.svg)](LICENSE)

**A full-stack Rust blog engine built with Leptos and Axum.** This
project powers [alexthola.com](https://alexthola.com) with server-side
rendering and a SurrealDB database.

## Table of Contents

- [Quick Start](#quick-start)
- [Features](#features)
- [Architecture](#architecture)
- [Development](#development)
- [Deployment](#deployment)
- [Documentation](#documentation)
- [Tech Stack](#tech-stack)
- [Security](#security)
- [Performance](#performance)
- [Roadmap](#roadmap)
- [Contributing](#contributing)
- [License](#license)

## Quick Start

Get a local development environment running:

```bash
git clone https://github.com/athola/blog.git
cd blog
make install-pkgs        # installs the cargo tools listed in .config.mk
make install-surrealdb   # downloads SurrealDB into ~/.surrealdb
make watch               # starts the database, applies the migrations, serves with live reload
```

Visit `http://127.0.0.1:3007`. The database starts without posts.
`make help` lists every target.

## Features

- **Server-side rendering** via Leptos and Axum for fast first paint and
  progressive hydration.
- **SurrealDB 4.x** for posts, projects and notes, with the schema under
  `migrations/`. The server reconnects by itself.
- **Markdown with math**: KaTeX rendering for technical posts.
- **A look of its own**: a parts catalog in a green cover, with root
  system figures computed in Rust. See
  [`docs/design-decisions.md`](docs/design-decisions.md).
- **Search and contact without JavaScript**: both are plain forms that
  get faster once the client loads.
- **Light and dark themes** that follow the system until the switch in the
  header is used.
- **Self-hosted fonts**: Archivo, Atkinson Hyperlegible Next, and
  Atkinson Hyperlegible Mono.
- **WebAssembly frontend** compiled by `cargo-leptos` and compressed by the
  server on request.
- **GitHub and X activity** copied into the notes and project pages.
- **Reproducible deployments**: containerized via `Dockerfile` and
  shipped to DigitalOcean App Platform with Caddy fronting SurrealDB
  (see [Deployment](#deployment)).

## Architecture

```mermaid
graph LR
    U[Browser] --> APP[Axum app<br/>SSR + API<br/>DO App Platform]
    APP --> WASM[Leptos WASM<br/>hydrated client]
    APP -->|TLS :8443| CADDY[Caddy reverse proxy<br/>droplet]
    CADDY -->|localhost :8000| DB[SurrealDB 4.x<br/>droplet]

    style APP fill:#10b981,stroke:#047857,color:#0b1f17
    style WASM fill:#e3f2fd,stroke:#1e40af,color:#0b1f42
    style CADDY fill:#a78bfa,stroke:#5b21b6,color:#1e1b4b
    style DB fill:#f59e0b,stroke:#b45309,color:#3b1d03
```

### Core components

- **`frontend/`**: Leptos client compiled to WASM.
- **`app/`**: shared component library and routing. Routes live at
  `app/src/{home,post,archive,notes,references,about,colophon,contact}.rs`;
  reusable UI lives in `app/src/components/`.
- **`server/`**: Axum application handling SSR, API routes, and
  database access. Includes RSS, Atom, sitemap, raw-markdown, and
  random-post handlers in `server/src/feeds.rs`.
- **`markdown/`**: Markdown pipeline with KaTeX math support.
- **`shared_utils/`**: cross-crate helpers and types.
- **Build system**: `cargo-leptos` for the site, and `make` targets for
  everything else.

### Routes

| Path | Purpose |
|---|---|
| `/` | Catalog: new posts, posts by topic, projects, notes, figures |
| `/post/:slug` | Reading page with contents list and related posts |
| `/post/:slug/raw.md` | Raw markdown alternate per post |
| `/archive` | All posts by year (supports `?q=` and `?tag=`) |
| `/notes` | Microblog stream (replaces legacy `/activity`) |
| `/references` | Projects, their languages, and their latest activity |
| `/about` | Bio, links, colophon link, JSON-LD Person |
| `/colophon` | Stack, fonts, source, license |
| `/contact` | Contact form |
| `/random` | Redirects to a random published post |
| `/feed/feed.xml` | Atom 1.0 |
| `/feed/rss.xml` | RSS 2.0 |
| `/sitemap.xml` | XML sitemap |

## Development

### Prerequisites

- **[rustup](https://rustup.rs/)**: installs the Rust version and WASM target
  in `rust-toolchain.toml` on the first build.
- **`cargo-leptos`** and other cargo tools: installed by
  `make install-pkgs`.
- **SurrealDB 4.1+**: installed via `make install-surrealdb` or from
  [surrealdb.com](https://surrealdb.com/).
- **`jq`** and **`curl`**: used to apply the migrations.
- **Node.js**: only for `make lint-md` and `make precommit`, which run
  `markdownlint-cli2` through `npx`, and for `scripts/test_image.sh`.

### Available commands

```bash
# Daily development
make dev             # live-reload frontend + backend (alias: watch)
make all             # build workspace and run tests

# Build
make build           # debug build
make build-release   # optimized site, as deployed
make check           # fast type-check without codegen
make clean           # remove build artifacts

# Quality gates
make fmt             # format code
make lint            # clippy with warnings as errors
make validate        # every check, plus an optimized build and coverage
make test            # run full test suite
make test-coverage   # lcov report (HTML: make test-coverage-html)

# CI pipeline
make ci              # fmt check + lint + test + release build

# Docker (production image)
docker build -t blog .
scripts/test_image.sh blog   # runs it against a throwaway database
```

Run `make help` for the full list of targets.

## Deployment

Production is deployed to DigitalOcean App Platform with SurrealDB
hosted on a dedicated Droplet. The app reaches it over public HTTPS: a
**Caddy reverse proxy** on the droplet terminates TLS on `:8443` and
forwards to SurrealDB, which only listens on `127.0.0.1:8000`.

**Every push to `master` is deployed at once**, whatever the GitHub
workflows say.

Estimated monthly cost: ~$26 ($12 app, $12 Droplet, $2.40 backups).

See the [Deployment Guide](DEPLOYMENT.md) for the full walkthrough:
setting up the database, Caddy and the app, upgrading SurrealDB, and
troubleshooting.

## Documentation

- [Architecture](wiki/Architecture.md): component breakdown and data
  flow.
- [API Reference](wiki/API-Reference.md): HTTP endpoints and data
  models.
- [Development Workflow](wiki/Development-Workflow.md): local setup,
  testing, and common `make` targets.
- [Deployment Guide](DEPLOYMENT.md): DigitalOcean and Caddy production
  setup.
- [Security Guide](wiki/Security-Guide.md): what protects the site, and
  what does not.
- [Security Policy](SECURITY.md): vulnerability reporting.
- [Roadmap](PLAN.md): planned features and ordering rationale.

## Tech Stack

- **[Leptos](https://leptos.dev/)**: full-stack Rust framework with
  fine-grained reactivity.
- **[Axum](https://github.com/tokio-rs/axum)**: async web framework
  built on Tokio and Tower.
- **[SurrealDB](https://surrealdb.com/)**: multi-model
  database.
- **[TailwindCSS](https://tailwindcss.com/)**: utility-first styling.
- **[KaTeX](https://katex.org/)**: fast math typesetting for posts.

## Security

- **Secret scanning**: gitleaks checks the whole history on every pull
  request and weekly. Run it yourself with `./scripts/run_secret_scan.sh`.
- **Dependency audits**: `cargo audit` runs when `Cargo.lock` changes and
  weekly. Run it yourself with `make security`.
- **Database**: anyone can reach Caddy's port, so the SurrealDB password
  protects the data. See the
  [Security Guide](wiki/Security-Guide.md#database).

To report a vulnerability, follow the disclosure process in
[SECURITY.md](SECURITY.md). **Do not open a public GitHub issue for
security reports.**

## Performance

CI fails when the WASM bundle grows past 7 MB before `wasm-opt` and
compression. It was 6.4 MB when the limit was set. Nothing measures page
load or query times.

## Roadmap

[PLAN.md](PLAN.md) lists planned features.

## Contributing

Contributions are welcome. Please open an issue to discuss proposed
changes before submitting a pull request. Run `make validate` before
pushing.

## License

Licensed under the GNU Affero General Public License v3.0. See
[LICENSE](LICENSE) for the full text.
