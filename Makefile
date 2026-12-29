SHELL := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

CARGO ?= cargo
BUN ?= bun
BUF ?= buf

.PHONY: help setup proto proto-rust proto-ts fmt fmt-check lint rust-fmt rust-lint rust-test rust-qa rust-build \
        ts-lint ts-typecheck ts-test build build-site build-extension \
        build-desktop check clean

help: ## Show available Inkling workspace targets
	@awk 'BEGIN {FS = ":.*## "} /^[a-zA-Z0-9_-]+:.*## / {printf "  \033[36m%-18s\033[0m %s\n", $$1, $$2}' $(MAKEFILE_LIST)

setup: ## Install JS workspace dependencies
	$(BUN) install --frozen-lockfile

proto-ts: ## Regenerate checked-in TypeScript ConnectRPC bindings
	$(BUF) generate proto --template proto/buf.gen.yaml

proto: proto-ts ## Regenerate all checked-in Protobuf bindings
	$(CARGO) check -p inkling-proto

rust-fmt: ## Check Rust formatting across all workspace crates
	$(CARGO) fmt --all -- --check

rust-lint: ## Run strict Clippy across all workspace crates
	$(CARGO) clippy --workspace --all-targets -- -D warnings

rust-test: ## Run all Rust workspace unit and integration tests
	$(CARGO) test --workspace

rust-qa: ## Run automated headless Rune UI QA suite
	$(CARGO) run -p inkling-qa -- run

rust-build: ## Build all Rust workspace release binaries
	$(CARGO) build --workspace --release

ts-lint: ## Run oxlint across remaining TypeScript packages and apps
	$(BUN) x oxlint

ts-typecheck: ## Run TypeScript typechecking across remaining packages
	$(BUN) run --cwd packages/inkling-wasm typecheck
	$(BUN) run --cwd packages/inkling-rpc typecheck
	$(BUN) run --cwd packages/inkling-library-core typecheck
	$(BUN) run --cwd apps/extension typecheck
	$(BUN) run --cwd apps/site typecheck

ts-test: ## Run Bun tests across remaining packages, extension, and site
	$(BUN) test packages apps/extension apps/site tools/repo/vocabulary.test.ts

fmt: ## Format Rust and TypeScript sources
	$(CARGO) fmt --all
	$(BUN) x oxfmt

fmt-check: rust-fmt ## Verify Rust and TypeScript formatting
	$(BUN) x oxfmt --check

lint: rust-lint ts-lint ## Run Rust and TypeScript linters

test: rust-test rust-qa ts-test ## Run Rust, QA, and TypeScript test suites

build-site: ## Build marketing site
	$(BUN) run --cwd apps/site build

build-extension: ## Build Chrome MV3 extension bundle
	$(BUN) run --cwd apps/extension build

build-desktop: ## Build native Rust desktop binary (Anomaly Rune)
	$(CARGO) build --release -p inkling-app -p inkling-service -p inkling-cli

build: build-extension build-desktop ## Build extension and native Rust binaries

version-check: ## Verify all manifests match root VERSION
	$(CARGO) run -p inkling-xtask -- version --check

version-sync: ## Sync all manifests from root VERSION
	$(CARGO) run -p inkling-xtask -- version --sync

site-shots: ## Capture native Linux Rune screenshots into assets/screenshots/
	$(CARGO) run -p inkling-xtask -- site-shots

check: version-check rust-fmt rust-lint rust-test rust-qa ts-typecheck ts-test build-extension ## Run full verification suite

clean: ## Clean build outputs
	rm -rf target dist .artifacts apps/site/public/demo apps/site/dist apps/site/.tanstack apps/site/.output
