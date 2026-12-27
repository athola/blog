.POSIX:

SHELL := /bin/bash
.DELETE_ON_ERROR:
.DEFAULT_GOAL := help

.PHONY: help format fmt build build-release rebuild rebuild-clean \
	lint lint-fix lint-md lint-tokens test test-server-integration test-report \
	test-coverage test-coverage-html test-retry test-email test-migrations \
	build-assets install-pkgs install-test-tools \
	install-surrealdb upgrade security outdated sort spellcheck udeps bloat \
	init-db start-db stop-db reset-db watch teardown clean-test-artifacts \
	validate server server-release precommit githooks \
	clean check docs dev ci all

format: fmt
dev: watch
all: build test

include .config.mk

CARGO_MAKE_CMD := cargo make --makefile Makefile.toml
ECHO_PREFIX := @echo '[$@]:'
SCRIPTS_DIR := ./scripts

define BRIDGE_CARGO_MAKE
$1:
	$(ECHO_PREFIX) $2
	@$(CARGO_MAKE_CMD) $1
endef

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
	@echo "  build-release       : Build workspace artifacts (release)"
	@echo "  check               : Fast type-check without codegen"
	@echo "  clean               : Remove build artifacts"
	@echo ""
	@echo "Quality:"
	@echo "  fmt / format        : Format Rust sources"
	@echo "  lint                : Run clippy with warnings as errors"
	@echo "  lint-md             : Lint Markdown files with markdownlint-cli2"
	@echo "  lint-fix            : Apply clippy autofixes where possible"
	@echo "  lint-tokens         : Block bg-[#hex] / text-[#hex] in component code"
	@echo "  precommit           : Run fast checks the pre-commit hook depends on"
	@echo "  validate            : Run full validation workflow"
	@echo ""
	@echo "Testing:"
	@echo "  test                : Run every test, including server integration"
	@echo "  test-server-integration : Server integration tests only (needs surreal)"
	@echo "  test-email          : Email-focused nextest suite"
	@echo "  test-migrations     : Database migration tests only"
	@echo "  test-retry          : Retry-focused nextest suite"
	@echo "  test-coverage       : Generate lcov coverage report"
	@echo "  test-coverage-html  : Generate HTML coverage report"
	@echo "  test-report         : Run nextest CI profile"
	@echo ""
	@echo "Database:"
	@echo "  start-db / stop-db  : Manage local SurrealDB instance"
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
	@echo "  install-surrealdb   : Download SurrealDB locally"
	@echo "  build-assets        : Build frontend assets required by tests"
	@echo "  githooks            : Point git core.hooksPath at ./githooks/"
	@echo ""
	@echo "Maintenance:"
	@echo "  upgrade             : Update workspace dependencies"
	@echo "  security            : Run cargo audit"
	@echo "  outdated            : Check dependency versions"
	@echo "  sort                : Sort Cargo manifests"
	@echo "  spellcheck          : Spellcheck documentation"
	@echo "  udeps               : Detect unused dependencies (nightly)"
	@echo "  bloat               : Inspect binary bloat"

build:
	$(ECHO_PREFIX) Building $(PROJECT) {debug}
	@cargo build --workspace

build-release:
	$(ECHO_PREFIX) Building $(PROJECT) {release}
	@cargo build --workspace --release

rebuild:
	$(ECHO_PREFIX) Rebuilding $(PROJECT)
	@$(CARGO_MAKE_CMD) rebuild

rebuild-clean:
	$(ECHO_PREFIX) Rebuilding $(PROJECT) from a clean state
	@$(CARGO_MAKE_CMD) rebuild-clean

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
	@$(CARGO_MAKE_CMD) lint
	@echo "Running tests..."
	@$(MAKE) test
	@echo "Building release..."
	@cargo build --workspace --release
	@echo "CI pipeline completed successfully"

fmt:
	$(ECHO_PREFIX) Formatting $(PROJECT)
	@cargo fmt --all

lint:
	$(ECHO_PREFIX) Linting $(PROJECT)
	@$(CARGO_MAKE_CMD) lint

lint-fix:
	$(ECHO_PREFIX) Applying clippy fixes
	@$(CARGO_MAKE_CMD) lint-fix

lint-tokens:
	$(ECHO_PREFIX) Checking token discipline
	@$(SCRIPTS_DIR)/lint_tokens.sh

## --- Testing workflow ----------------------------------------------------

build-assets:
	$(ECHO_PREFIX) Building frontend assets
	@if ! rustup target list --installed | grep -q "wasm32-unknown-unknown"; then \
		echo "Installing WebAssembly target..."; \
		rustup target add wasm32-unknown-unknown; \
	fi
	@if ! ls target/site/pkg/blog*.css target/site/pkg/blog*.js target/site/pkg/blog*.wasm >/dev/null 2>&1; then \
		echo "Assets missing or incomplete, rebuilding..."; \
		cargo leptos build; \
	else \
		echo "Assets already exist, skipping build"; \
	fi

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
	@cargo test --test migration_core_tests

$(eval $(call BRIDGE_CARGO_MAKE,test-report,Running nextest CI profile))
$(eval $(call BRIDGE_CARGO_MAKE,test-coverage,Generating lcov coverage report))
$(eval $(call BRIDGE_CARGO_MAKE,test-coverage-html,Generating HTML coverage report))
$(eval $(call BRIDGE_CARGO_MAKE,test-retry,Running retry-focused tests))
$(eval $(call BRIDGE_CARGO_MAKE,test-email,Running email-focused tests))
$(eval $(call BRIDGE_CARGO_MAKE,clean-test-artifacts,Removing cached test artifacts))
$(eval $(call BRIDGE_CARGO_MAKE,install-test-tools,Installing cargo-nextest and cargo-llvm-cov))

## --- Tooling & maintenance ------------------------------------------------

install-pkgs:
	$(ECHO_PREFIX) Installing ${RUST_PKGS}
	@cargo install ${RUST_PKGS}

install-surrealdb:
	$(ECHO_PREFIX) Installing SurrealDB
	@if command -v surreal >/dev/null 2>&1; then \
		echo "SurrealDB already installed: $$(surreal --version)"; \
	else \
		echo "Downloading SurrealDB v3.1.5..."; \
		mkdir -p $(HOME)/.surrealdb; \
		cd $(HOME)/.surrealdb && \
		curl -sSL https://github.com/surrealdb/surrealdb/releases/download/v3.1.5/surreal-v3.1.5.linux-amd64.tgz -o surreal.tgz && \
		tar -xzf surreal.tgz && \
		chmod +x surreal && \
		rm surreal.tgz && \
		echo 'export PATH="$$HOME/.surrealdb:$$PATH"' >> $(HOME)/.bashrc || true; \
		echo "SurrealDB installed. Add $(HOME)/.surrealdb to your PATH"; \
	fi

$(eval $(call BRIDGE_CARGO_MAKE,upgrade,Upgrading workspace dependencies))
$(eval $(call BRIDGE_CARGO_MAKE,security,Running cargo audit))
$(eval $(call BRIDGE_CARGO_MAKE,outdated,Checking for out-of-date dependencies))
$(eval $(call BRIDGE_CARGO_MAKE,sort,Sorting Cargo manifests))
$(eval $(call BRIDGE_CARGO_MAKE,spellcheck,Running cargo spellcheck))
$(eval $(call BRIDGE_CARGO_MAKE,udeps,Running cargo-udeps (nightly)))
$(eval $(call BRIDGE_CARGO_MAKE,bloat,Inspecting binary bloat))

lint-md:
	$(ECHO_PREFIX) Linting Markdown
	@./scripts/lint-markdown.sh

precommit:
	$(ECHO_PREFIX) Running pre-commit checks
	@$(MAKE) fmt
	@$(MAKE) lint
	@$(MAKE) lint-md
	@./scripts/validate_migrations.sh
	@./scripts/validate_ci_env.sh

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
		lsof -ti:3002 | xargs -r kill 2>/dev/null || true; \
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
	@echo "Running security audit..."
	@if command -v cargo-audit >/dev/null 2>&1; then \
		cargo audit --no-fetch --deny warnings || echo "Warning: Security audit found issues"; \
	else \
		echo "Note: cargo-audit not installed; skipping security audit"; \
	fi
	@echo "Checking for unused dependencies..."
	@if command -v cargo-udeps >/dev/null 2>&1; then \
		if rustup toolchain list | grep -q '^nightly'; then \
			cargo +nightly udeps --all-targets || echo "Warning: Unused dependencies found"; \
		else \
			echo "Note: nightly toolchain not installed; skipping unused dependency check"; \
		fi; \
	else \
		echo "Note: cargo-udeps not installed; skipping unused dependency check"; \
	fi
	@echo "Building release profile..."
	@cargo build --workspace --profile server
	@echo "Running test coverage..."
	@if command -v cargo-llvm-cov >/dev/null 2>&1 && command -v cargo-nextest >/dev/null 2>&1; then \
		$(MAKE) test-coverage-html; \
	else \
		echo "Note: cargo-llvm-cov or cargo-nextest not installed; skipping coverage report generation"; \
	fi
	@echo "Validation complete"
