SHELL := /usr/bin/env bash
.SHELLFLAGS := -eu -o pipefail -c
.DEFAULT_GOAL := help

CARGO ?= cargo
BUN ?= bun
BUF ?= buf

.PHONY: help setup proto proto-rust proto-ts fmt fmt-check lint rust-fmt rust-lint rust-test rust-build \
        ts-lint ts-typecheck ts-test build build-renderer build-web build-site build-extension \
        build-desktop package-linux package-macos check clean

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

rust-build: ## Build all Rust workspace release binaries
	$(CARGO) build --workspace --release

ts-lint: ## Run oxlint across TypeScript packages and apps
	$(BUN) x oxlint

ts-typecheck: ## Run TypeScript typechecking across packages
	$(BUN) run --cwd packages/inkling-rpc typecheck
	$(BUN) run --cwd packages/inkling-library-core typecheck
	$(BUN) run --cwd packages/inkling-editor typecheck
	$(BUN) run --cwd packages/inkling-media typecheck
	$(BUN) run --cwd apps/extension typecheck

ts-test: ## Run Bun tests across packages, extension, site, and licenses
	$(BUN) test packages apps/extension apps/site apps/renderer/licenses

fmt: ## Format Rust and TypeScript sources
	$(CARGO) fmt --all
	$(BUN) x oxfmt

fmt-check: rust-fmt ## Verify Rust and TypeScript formatting
	$(BUN) x oxfmt --check

lint: rust-lint ts-lint ## Run Rust and TypeScript linters

test: rust-test ts-test ## Run Rust and TypeScript test suites

build-renderer: ## Build desktop renderer bundle
	$(BUN) run --cwd apps/renderer build

build-web: ## Build web preview bundle
	$(BUN) run --cwd apps/renderer build:web

build-site: ## Build marketing site and embedded demo
	$(BUN) run --cwd apps/site build

build-extension: ## Build Chrome MV3 extension bundle
	$(BUN) run --cwd apps/extension build

build-desktop: build-renderer ## Build native Tauri v2 desktop binary
	$(CARGO) build --release -p inkling-desktop -p inkling-service -p inkling-cli

build: build-renderer build-web build-extension build-desktop ## Build all frontends and native Rust binaries

package-linux: ## Build unsigned Linux .deb, .AppImage, and .tar.gz packages
	./packaging/linux/build.sh

package-macos: ## Build ad-hoc signed macOS .app, .dmg, and .tar.gz packages
	./packaging/macos/build.sh

version-check: ## Verify all manifests match root VERSION
	$(BUN) tools/repo/version.ts --check

version-sync: ## Sync all manifests from root VERSION
	$(BUN) tools/repo/version.ts --sync

check: version-check rust-fmt rust-lint rust-test ts-typecheck ts-test build-renderer build-web build-extension ## Run full verification suite

clean: ## Clean build outputs
	rm -rf target dist .artifacts apps/site/public/demo apps/site/dist apps/site/.tanstack apps/site/.output
