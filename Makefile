.POSIX:

SHELL := /bin/bash
.DELETE_ON_ERROR:
.DEFAULT_GOAL := help

.PHONY: help format fmt build build-release rebuild rebuild-clean \
	lint lint-fix lint-md lint-tokens test test-server-integration test-report \
	test-coverage test-coverage-html test-email test-migrations \
	build-assets install-pkgs install-test-tools \
	install-surrealdb upgrade security outdated sort spellcheck udeps bloat \
	init-db start-db stop-db reset-db watch teardown clean-test-artifacts \
	validate server server-release precommit githooks \
	clean check docs dev ci all

format: fmt
dev: watch
all: build test

include .config.mk

ECHO_PREFIX := @echo '[$@]:'
SCRIPTS_DIR := ./scripts

# `make install-surrealdb` installs here. The tests also look for `surreal` on PATH.
export PATH := $(HOME)/.surrealdb:$(PATH)

help:
	@echo "--------------------------------------"
	@echo "| Makefile commands for: $(PROJECT)"
	@echo "--------------------------------------"
	@echo ""
	@echo "Quick Start:"
	@echo "  dev / watch         : Start development server with live reload"
	@echo "  all                 : Build and test (default workflow)"
	@echo "  ci                  : Full CI pipeline (fmt-check + lint + test + build)"
	@echo ""
	@echo "Build:"
	@echo "  build               : Build workspace artifacts (debug)"
	@echo "  build-release       : Build the site as production does"
	@echo "  rebuild             : Format, build and test"
	@echo "  rebuild-clean       : Remove build artifacts, then rebuild"
	@echo "  check               : Fast type-check without codegen"
	@echo "  clean               : Remove build artifacts"
	@echo ""
	@echo "Quality:"
	@echo "  fmt / format        : Format Rust sources"
	@echo "  lint                : Run clippy with warnings as errors"
	@echo "  lint-md             : Lint Markdown files with markdownlint-cli2"
	@echo "  lint-fix            : Apply clippy autofixes where possible"
	@echo "  lint-tokens         : Block colors in component code that are not tokens"
	@echo "  precommit           : Run the checks of the pre-commit hook; changes no files"
	@echo "  validate            : Run full validation workflow"
	@echo ""
	@echo "Testing:"
	@echo "  test                : Run every test, including server integration"
	@echo "  test-server-integration : Server integration tests only (needs surreal)"
	@echo "  test-email          : Email-focused nextest suite"
	@echo "  test-migrations     : Database migration tests only (needs surreal)"
	@echo "  test-coverage       : Generate lcov coverage report"
	@echo "  test-coverage-html  : Generate HTML coverage report"
	@echo "  test-report         : Run nextest CI profile"
	@echo ""
	@echo "Database:"
	@echo "  start-db            : Start a local SurrealDB if needed and apply the schema"
	@echo "  stop-db             : Stop the SurrealDB that start-db started"
	@echo "  init-db             : Alias of start-db"
	@echo "  reset-db            : Stop, wipe, and restart database"
	@echo ""
	@echo "Documentation:"
	@echo "  docs                : Generate rustdoc documentation"
	@echo ""
	@echo "Server:"
	@echo "  server              : Run the server binary (debug)"
	@echo "  server-release      : Run the server binary (release)"
	@echo "  teardown            : Stop watch/dev processes"
	@echo ""
	@echo "Tooling:"
	@echo "  install-pkgs        : Install required Cargo tooling"
	@echo "  install-test-tools  : Install cargo-nextest / cargo-llvm-cov"
	@echo "  install-surrealdb   : Install SurrealDB into ~/.surrealdb"
	@echo "  build-assets        : Build frontend assets required by tests"
	@echo "  githooks            : Point git core.hooksPath at ./githooks/"
	@echo ""
	@echo "Maintenance:"
	@echo "  upgrade             : Update workspace dependencies"
	@echo "  security            : Fail on known vulnerabilities in dependencies"
	@echo "  outdated            : Check dependency versions"
	@echo "  sort                : Sort Cargo manifests"
	@echo "  spellcheck          : Spellcheck documentation"
	@echo "  udeps               : Detect unused dependencies"
	@echo "  bloat               : Inspect binary bloat"

build:
	$(ECHO_PREFIX) Building $(PROJECT) {debug}
	@cargo build --workspace

build-release:
	$(ECHO_PREFIX) Building $(PROJECT) {release}
	@cargo leptos build --release

rebuild:
	$(ECHO_PREFIX) Rebuilding $(PROJECT)
	@$(MAKE) fmt
	@$(MAKE) build
	@$(MAKE) test

rebuild-clean:
	$(ECHO_PREFIX) Rebuilding $(PROJECT) from a clean state
	@$(MAKE) clean
	@$(MAKE) rebuild

clean:
	$(ECHO_PREFIX) Cleaning build artifacts
	@cargo clean

check:
	$(ECHO_PREFIX) Type-checking $(PROJECT)
	@cargo check --workspace --all-targets

docs:
	$(ECHO_PREFIX) Generating documentation
	@cargo doc --workspace --no-deps
	@echo "Documentation available at: target/doc/server/index.html"

ci:
	$(ECHO_PREFIX) Running CI pipeline
	@echo "Checking formatting..."
	@cargo fmt --all -- --check
	@echo "Running linter..."
	@$(MAKE) lint
	@echo "Running tests..."
	@$(MAKE) test
	@echo "Building release..."
	@$(MAKE) build-release
	@echo "CI pipeline completed successfully"

fmt:
	$(ECHO_PREFIX) Formatting $(PROJECT)
	@cargo fmt --all

lint:
	$(ECHO_PREFIX) Linting $(PROJECT)
	@cargo clippy --workspace --all-targets --all-features -- -D warnings

lint-fix:
	$(ECHO_PREFIX) Applying clippy fixes
	@cargo clippy --workspace --fix --allow-dirty --allow-staged

lint-tokens:
	$(ECHO_PREFIX) Checking token discipline
	@$(SCRIPTS_DIR)/lint_tokens.sh

## --- Testing workflow ----------------------------------------------------

# Always built: a release build leaves files with other names in target/site, and
# the debug server would link to ones that are not there.
build-assets:
	$(ECHO_PREFIX) Building frontend assets
	@if ! rustup target list --installed | grep -q "wasm32-unknown-unknown"; then \
		echo "Installing WebAssembly target..."; \
		rustup target add wasm32-unknown-unknown; \
	fi
	@cargo leptos build --frontend-only

# A --workspace build also enables leptos/hydrate (from frontend) in the server
# binary, which then panics while rendering, so server is tested on its own.
test: build-assets
	$(ECHO_PREFIX) Testing $(PROJECT)
	@cargo test --workspace --exclude server --no-fail-fast
	@cargo test -p server --no-fail-fast

test-server-integration: build-assets
	$(ECHO_PREFIX) Running server integration tests
	@cargo test -p server --test server_integration_tests

test-migrations:
	$(ECHO_PREFIX) Running migration tests
	@$(SCRIPTS_DIR)/test_apply_migrations.sh
	@cargo test --test migration_core_tests

test-report: install-test-tools
	$(ECHO_PREFIX) Running nextest CI profile
	@cargo nextest run --workspace --exclude frontend --profile ci

test-email: install-test-tools
	$(ECHO_PREFIX) Running email-focused tests
	@cargo nextest run --workspace --exclude frontend -- email

# "functions have mismatched data" warnings are expected: generic and inline
# functions are compiled into several crates.
test-coverage: install-test-tools
	$(ECHO_PREFIX) Generating lcov coverage report
	@mkdir -p test-results/coverage
	@cargo llvm-cov clean --workspace
	@cargo llvm-cov nextest --workspace --exclude frontend --lib --bins --lcov --output-path test-results/coverage/lcov.info
	@echo "Coverage report: test-results/coverage/lcov.info"

test-coverage-html: install-test-tools
	$(ECHO_PREFIX) Generating HTML coverage report
	@cargo llvm-cov clean --workspace
	@cargo llvm-cov nextest --workspace --exclude frontend --lib --bins --html --output-dir test-results/coverage
	@echo "Coverage report: test-results/coverage/html/index.html"

clean-test-artifacts:
	$(ECHO_PREFIX) Removing test reports
	@rm -rf test-results

install-test-tools:
	@command -v cargo-nextest >/dev/null 2>&1 || cargo install --locked cargo-nextest
	@command -v cargo-llvm-cov >/dev/null 2>&1 || cargo install --locked cargo-llvm-cov

## --- Tooling & maintenance ------------------------------------------------

install-pkgs:
	$(ECHO_PREFIX) Installing ${RUST_PKGS}
	@cargo install --locked ${RUST_PKGS}

install-surrealdb:
	$(ECHO_PREFIX) Installing SurrealDB
	@$(SCRIPTS_DIR)/install_surrealdb.sh

# `cargo upgrade` comes from cargo-edit.
upgrade:
	$(ECHO_PREFIX) Upgrading workspace dependencies
	@cargo upgrade
	@cargo update

# Fails on a vulnerability that .cargo/audit.toml does not accept with a reason.
security:
	$(ECHO_PREFIX) Checking dependencies for known vulnerabilities
	@cargo audit

outdated:
	$(ECHO_PREFIX) Checking for out-of-date dependencies
	@cargo outdated --workspace

sort:
	$(ECHO_PREFIX) Sorting Cargo manifests
	@cargo sort --workspace

spellcheck:
	$(ECHO_PREFIX) Running cargo spellcheck
	@cargo spellcheck fix

# cargo-machete, because cargo-udeps needs a nightly compiler.
udeps:
	$(ECHO_PREFIX) Checking for unused dependencies
	@cargo machete

bloat:
	$(ECHO_PREFIX) Inspecting the size of the server binary
	@cargo bloat --release -p server

lint-md:
	$(ECHO_PREFIX) Linting Markdown
	@./scripts/lint-markdown.sh

precommit:
	$(ECHO_PREFIX) Running pre-commit checks
	@cargo fmt --all -- --check
	@$(MAKE) lint
	@$(MAKE) lint-tokens
	@$(MAKE) lint-md
	@./scripts/validate_migrations.sh

githooks:
	$(ECHO_PREFIX) Installing git hooks
	@chmod +x githooks/pre-commit scripts/install-git-hooks.sh
	@./scripts/install-git-hooks.sh

## --- Database management --------------------------------------------------

init-db start-db:
	$(ECHO_PREFIX) Starting and initializing SurrealDB {background}
	@if [ -f .env ]; then set -a; . ./.env; set +a; fi; \
	bash $(SCRIPTS_DIR)/ensure-db-ready.sh

stop-db:
	$(ECHO_PREFIX) Stopping SurrealDB processes
	@bash $(SCRIPTS_DIR)/stop-db.sh

reset-db: stop-db
	$(ECHO_PREFIX) Resetting database state
	@if [ -f .env ]; then set -a; . ./.env; set +a; fi; \
	host=$${SURREAL_HOST:-127.0.0.1:8000}; \
	if curl -fsS --max-time 5 "http://$$host/health" >/dev/null 2>&1; then \
		echo "error: a database this checkout didn't start still runs at $$host. Stop it first." >&2; \
		exit 1; \
	fi
	@rm -rf rustblog.db rustblog_test_*.db
	@$(MAKE) start-db

## --- Development workflow -------------------------------------------------

watch:
	$(ECHO_PREFIX) Starting development watch {Ctrl+C to stop}
	@set -e; \
	$(MAKE) start-db; \
	trap 'echo "Stopping..."; $(MAKE) teardown; exit 0' INT TERM; \
	if [ -f .env ]; then set -a; . ./.env; set +a; fi; \
	cargo leptos watch; \
	$(MAKE) teardown

teardown:
	$(ECHO_PREFIX) Stopping development processes
	@echo "Killing any processes on reload port 3002..."
	@if command -v lsof >/dev/null 2>&1; then \
		lsof -tiTCP:3002 -sTCP:LISTEN | xargs -r kill 2>/dev/null || true; \
	elif command -v fuser >/dev/null 2>&1; then \
		fuser -k 3002/tcp 2>/dev/null || true; \
	elif command -v ss >/dev/null 2>&1; then \
		pid=$$(ss -ltnp "sport = :3002" 2>/dev/null | grep -oP 'pid=\K[0-9]+' | head -1); \
		if [ -n "$$pid" ]; then kill "$$pid" 2>/dev/null || true; fi; \
	fi
	@echo "Stopping database processes..."
	@$(MAKE) -s stop-db 2>/dev/null || true
	@echo "Development processes stopped"

server:
	$(ECHO_PREFIX) Running server {debug}
	@cargo run -p server

server-release:
	$(ECHO_PREFIX) Running server {release}
	@cargo run -p server --release

## --- Validation -----------------------------------------------------------

validate: fmt lint lint-tokens test
	$(ECHO_PREFIX) Validating $(PROJECT) for PR submission
	@echo "Running security scans..."
	@$(SCRIPTS_DIR)/run_secret_scan.sh
	@$(MAKE) security
	@echo "Building release..."
	@$(MAKE) build-release
	@echo "Running test coverage..."
	@$(MAKE) test-coverage-html
	@echo "Validation complete"
