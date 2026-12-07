# Rust workspace builds, checks, lints, formatting, and per-package tests.
# Recipes run from the repository root.

set working-directory := '../..'
set positional-arguments

import 'database.just'

[doc("Type-check the Rust workspace (warnings denied, SQLx offline).")]
workspace-check:
    RUSTFLAGS=-Dwarnings RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always SQLX_OFFLINE=true mj --name rust-check-workspace -- cargo check --workspace --all-features --exclude sync_service
    RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always SQLX_OFFLINE=true mj --name rust-check-sync-service -- cargo check -p sync_service

[doc("Lint the Rust workspace with clippy (warnings denied, SQLx offline).")]
clippy:
    RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always SQLX_OFFLINE=true mj --name clippy-workspace -- cargo clippy --workspace --all-features --exclude sync_service
    RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always SQLX_OFFLINE=true mj --name clippy-sync-service -- cargo clippy -p sync_service -- -A clippy::unnecessary_map_or -A clippy::collapsible_if
    RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always SQLX_OFFLINE=true mj --name clippy-soup-no-default-features -- cargo clippy -p soup_core --no-default-features

# This can be used in any crate that uses macrodb under the hood
# Regenerate the workspace's offline SQLx cache (.sqlx) from the local MacroDB.
[no-cd]
prepare-db:
    DATABASE_URL={{ DATABASE_URL }} cargo sqlx prepare --workspace -- --workspace --exclude sync_service --all-features

[doc("Format the Rust workspace.")]
fmt:
    SQLX_OFFLINE=true cargo fmt

# Regenerate dependency-unification metadata after changing any Cargo.toml:
# the workspace-hack crate (feature unification, see .config/hakari.toml) and
# the per-artifact dep closure map consumed by the flake's deploy builds.
# Runs the lock-pinned generator in tooling/xtask/, so local runs always match CI.
# CI fails if either artifact is stale.
[doc("Regenerate the workspace-hack crate and the dependency closure map.")]
hakari:
    cargo run -p xtask -- deps

[doc("Remove cargo build output.")]
clean:
    cargo clean
    git restore target/lambda

[doc("Build the workspace with the SQLx cache.")]
build:
    SQLX_OFFLINE=true mj --name cargo-build -- cargo build

# Test one Cargo package; arguments after the package go to `cargo test`.
# SQLX_OFFLINE stays unset: tests compile against the live database.
[doc("Test one Cargo package; extra arguments go to `cargo test`.")]
test PACKAGE *ARGS:
    pkg="$1"; shift; mj --name rust-test -- cargo test -p "$pkg" "$@"
