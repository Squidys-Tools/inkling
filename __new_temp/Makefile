SHELL := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

CARGO ?= cargo
BUN ?= bun

.PHONY: help fmt fmt-check lint rust-fmt rust-lint rust-test rust-build test check clean

help: ## Show __new_temp workspace targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  \033[36m%-16s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

rust-fmt: ## Check Rust formatting across the workspace
	$(CARGO) fmt --all -- --check

rust-lint: ## Run clippy across all workspace crates
	$(CARGO) clippy --workspace --all-targets -- -D warnings

rust-test: ## Run all Rust workspace tests
	$(CARGO) test --workspace

rust-build: ## Build all Rust workspace release binaries
	$(CARGO) build --workspace --release

fmt: ## Format Rust and TypeScript sources
	$(CARGO) fmt --all
	$(BUN) x oxfmt

fmt-check: rust-fmt ## Check formatting across Rust and TypeScript
	$(BUN) x oxfmt --check

lint: rust-lint ## Run Rust and TypeScript linters
	$(BUN) run lint

test: rust-test ## Run Rust and TypeScript tests
	$(BUN) run test

check: fmt-check lint test ## Run every verification gate

clean: ## Clean workspace build outputs
	rm -rf target dist .artifacts
