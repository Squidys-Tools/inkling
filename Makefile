SHELL := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

BUN ?= bun
CARGO ?= cargo
NEW_DIR := __new_temp

.PHONY: help install fmt fmt-check lint typecheck knip test check \
        build-web build-site build-extension build-app \
        rust-fmt rust-lint rust-test rust-build rust-check \
        new-fmt new-lint new-test new-check \
        package-linux package-mac package-win clean

help: ## Show available targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

install: ## Install JS dependencies with frozen lockfile
	$(BUN) install --frozen-lockfile

fmt: ## Format TypeScript and Rust code
	$(BUN) x oxfmt
	$(CARGO) fmt --manifest-path apps/library-service/Cargo.toml
	$(CARGO) fmt --manifest-path apps/companion/Cargo.toml
	$(CARGO) fmt --manifest-path apps/installer/Cargo.toml
	$(CARGO) fmt --manifest-path apps/setup/Cargo.toml

fmt-check: ## Verify TypeScript and Rust formatting
	$(BUN) x oxfmt --check
	$(CARGO) fmt --check --manifest-path apps/library-service/Cargo.toml
	$(CARGO) fmt --check --manifest-path apps/companion/Cargo.toml
	$(CARGO) fmt --check --manifest-path apps/installer/Cargo.toml
	$(CARGO) fmt --check --manifest-path apps/setup/Cargo.toml

lint: ## Run oxlint and formatting check
	$(BUN) run lint

typecheck: ## Run tsc-rs across all TypeScript projects
	$(BUN) run typecheck

knip: ## Check for unused files, exports, and dependencies
	$(BUN) run knip

test: ## Run TypeScript unit tests
	$(BUN) run test

build-web: ## Build hosted/preview web renderer
	$(BUN) run build:web

build-site: ## Build marketing site
	$(BUN) run build:site

build-extension: ## Build browser extension
	$(BUN) run build:extension

build-app: ## Build Electron desktop bundle
	$(BUN) run build:app

rust-fmt: ## Check Rust formatting across all crates
	$(CARGO) fmt --check --manifest-path apps/library-service/Cargo.toml
	$(CARGO) fmt --check --manifest-path apps/companion/Cargo.toml
	$(CARGO) fmt --check --manifest-path apps/installer/Cargo.toml

rust-lint: ## Run clippy with -D warnings on Rust library-service
	$(CARGO) clippy --locked --manifest-path apps/library-service/Cargo.toml --all-targets -- -D warnings

rust-test: ## Run Rust library-service tests
	$(CARGO) test --locked --manifest-path apps/library-service/Cargo.toml

rust-build: ## Build release Rust library-service binaries
	$(CARGO) build --release --locked --manifest-path apps/library-service/Cargo.toml

rust-check: rust-fmt rust-lint rust-test ## Run all Rust verification gates

check: typecheck lint knip test build-web build-site build-extension ## Run all JS/TS verification gates

new-fmt: ## Check formatting in __new_temp workspace
	@if [ -f "$(NEW_DIR)/Makefile" ]; then $(MAKE) -C "$(NEW_DIR)" fmt-check; fi

new-lint: ## Run linters in __new_temp workspace
	@if [ -f "$(NEW_DIR)/Makefile" ]; then $(MAKE) -C "$(NEW_DIR)" lint; fi

new-test: ## Run tests in __new_temp workspace
	@if [ -f "$(NEW_DIR)/Makefile" ]; then $(MAKE) -C "$(NEW_DIR)" test; fi

new-check: ## Run all verification gates in __new_temp workspace
	@if [ -f "$(NEW_DIR)/Makefile" ]; then $(MAKE) -C "$(NEW_DIR)" check; fi

package-linux: ## Build unsigned Linux packages (.deb and .AppImage)
	$(BUN) run dist -- --linux

package-mac: ## Build unsigned macOS packages (.dmg, ad-hoc signed)
	CSC_IDENTITY_AUTO_DISCOVERY=false $(BUN) run dist -- --mac

package-win: ## Build unsigned Windows packages (NSIS)
	CSC_IDENTITY_AUTO_DISCOVERY=false $(BUN) run dist -- --win

clean: ## Remove local build artifacts
	rm -rf dist .artifacts
