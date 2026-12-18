# PeltyCMS developer commands. Run `make help`.
# Every target is a thin wrapper around `cargo xtask <target>` (the `xtask`
# crate), which also works on Windows/macOS without make or bash:
#   cargo xtask help    cargo dev    cargo xtask build ...
# Cargo needs the addon submodules to resolve the workspace, so every target
# first downloads any that are missing. It also turns on submodule.recurse (for
# this clone, unless already set) so `git pull` moves them to the pinned commits.
# Submodules that are already checked out are never touched here.
submodules: ## Download missing addon submodules, keep them in sync on git pull
	@if [ -e .git ]; then \
		git config --get submodule.recurse >/dev/null || git config --local submodule.recurse true; \
		status=$$(git submodule status) || exit 1; \
		missing=$$(printf '%s\n' "$$status" | sed -n 's/^-[0-9a-f]* //p'); \
		if [ -n "$$missing" ]; then \
			echo "==> Downloading missing addon submodules"; \
			git submodule update --init --recursive --jobs 8 -- $$missing; \
		fi; \
	fi
.PHONY: submodules

# `make cli status`: every word after `cli` goes to pelty, so no other
# target is defined (`make cli addon pack x` must not also run `make addon`).
ifeq (cli,$(firstword $(MAKECMDGOALS)))
CLI_WORDS := $(wordlist 2,$(words $(MAKECMDGOALS)),$(MAKECMDGOALS))
cli: submodules
	cargo run -q -p pelty-server --bin pelty -- $(or $(ARGS),$(CLI_WORDS),help)
%:
	@:
.PHONY: cli
else
.DEFAULT_GOAL := help
XTASK := cargo xtask
ADDONS_TARGET ?= $(CURDIR)/target/addons
export ADDONS_TARGET

help: submodules ## Show this help
	@$(XTASK) help

dev: submodules ## Postgres + migrations + backend (cargo-watch if installed) + Vite; stops prior PeltyCMS dev first
	$(XTASK) dev

stop: submodules ## Stop leftover PeltyCMS backend/Vite from a previous make dev
	$(XTASK) stop

backend: submodules ## Backend only (cargo run, or cargo watch if installed)
	$(XTASK) backend

frontend: submodules ## Frontend only (Vite dev server, proxies /api to the backend)
	$(XTASK) frontend

build: submodules ## Release build: frontend, server binary, addon zips, generated docs
	$(XTASK) build

docs: submodules ## Generate the user docs (target/docs) and developer docs (target/docs/developers), with coverage report
	$(XTASK) docs

addons: submodules ## Build every WASM addon into extensions/addons/dist/*.zip
	$(XTASK) addons

addon: submodules ## Scaffold a new WASM addon (NEW=<id> KIND=gateway|provisioning|registrar|captcha|sso|integration)
	$(XTASK) addon $(NEW) --kind $(or $(KIND),integration)

tui: submodules ## Full-screen manager: users, settings, addons, backups, audit log
	cargo run -q -p pelty-server --bin pelty -- tui

cli: submodules ## The pelty CLI: make cli user list (flags: make cli ARGS='user create a@b.co --role admin')
	cargo run -q -p pelty-server --bin pelty -- $(or $(ARGS),help)

test: submodules ## Rust workspace tests (needs TEST_DATABASE_URL) + frontend tests
	$(XTASK) test

lint: submodules ## clippy + TypeScript check
	$(XTASK) lint

db: submodules ## Start the dev Postgres if needed, create and migrate the DATABASE_URL database
	$(XTASK) db

db-reset: submodules ## Drop and recreate the DATABASE_URL database, then migrate
	$(XTASK) db-reset

seed: submodules ## Load demo data into a running server (ADMIN_EMAIL, ADMIN_PASSWORD, CLIENT_PASSWORD)
	$(XTASK) seed

seed-extra: submodules ## More demo data for newer features (after make seed, same env)
	$(XTASK) seed-extra

docker: submodules ## Build the Docker image (peltycms:latest)
	$(XTASK) docker

# Rust equivalent of frontend `ncu` / `ncu -u` (needs: cargo install cargo-edit).
# `cargo update` alone only moves the lockfile within existing Cargo.toml ranges.
deps-rust: submodules ## Like ncu (compatible): bump Cargo.toml within semver, refresh lockfile
	@command -v cargo-upgrade >/dev/null || { echo "install: cargo install cargo-edit"; exit 1; }
	cargo upgrade
	cargo update

deps-rust-latest: submodules ## Like ncu -u: bump Cargo.toml to latest including majors (often needs code fixes)
	@command -v cargo-upgrade >/dev/null || { echo "install: cargo install cargo-edit"; exit 1; }
	cargo upgrade --incompatible
	cargo update

clean: submodules ## Remove build outputs (target/, frontend/dist, addon zips)
	$(XTASK) clean

.PHONY: help dev stop backend frontend build docs addons addon tui cli test lint db db-reset seed seed-extra docker deps-rust deps-rust-latest clean
endif
