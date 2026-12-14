import './database.just'

mod sqlx './sqlx.just'

# With arguments, checks only what they select (`cargo check` arguments).
# Type-check the workspace as CI does, or one package: `just rust-check -p <package>`.
rust-check *ARGS:
    #!/usr/bin/env bash
    set -euo pipefail
    # Keep dependency fingerprints compatible with the sync and Clippy passes.
    export RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always
    if [ $# -gt 0 ]; then
        # RUSTFLAGS replaces .cargo/config.toml's wasm32 rustflags; keep them.
        if [[ " $* " == *wasm32-unknown-unknown* ]]; then RUSTFLAGS+=' --cfg getrandom_backend="wasm_js"'; fi
        SQLX_OFFLINE="${SQLX_OFFLINE:-true}" exec mj --name rust-check-package --cpus 16 --mem 32G --io 1 --placement any -- cargo check "$@"
    fi
    export SQLX_OFFLINE=true
    mj --name rust-check-workspace --cpus 32 --mem 64G --io 2 --placement any -- cargo check --workspace --all-features --exclude sync_service
    mj --name rust-check-sync-service --cpus 16 --mem 32G --io 1 --placement any -- cargo check -p sync_service

# With arguments, lints only what they select (`cargo clippy` arguments).
# Clippy the workspace as CI does, or one package: `just clippy -p <package> --all-targets`.
clippy *ARGS:
    #!/usr/bin/env bash
    set -euo pipefail
    export RUSTFLAGS="-Dwarnings -Dclippy::disallowed_methods" RUSTDOCFLAGS=-Dwarnings CARGO_TERM_COLOR=always
    if [ $# -gt 0 ]; then
        # RUSTFLAGS replaces .cargo/config.toml's wasm32 rustflags; keep them.
        if [[ " $* " == *wasm32-unknown-unknown* ]]; then RUSTFLAGS+=' --cfg getrandom_backend="wasm_js"'; fi
        SQLX_OFFLINE="${SQLX_OFFLINE:-true}" exec mj --name clippy-package --cpus 16 --mem 32G --io 1 --placement any -- cargo clippy "$@"
    fi
    export SQLX_OFFLINE=true
    mj --name clippy-workspace --cpus 32 --mem 64G --io 2 --placement any -- cargo clippy --workspace --all-features --exclude sync_service
    mj --name clippy-sync-service --cpus 16 --mem 32G --io 1 --placement any -- cargo clippy -p sync_service -- -A clippy::unnecessary_map_or -A clippy::collapsible_if
    mj --name clippy-soup-no-default-features --cpus 16 --mem 32G --io 1 --placement any -- cargo clippy -p soup_core --no-default-features

# Arguments go to `cargo test` unchanged: `-p` (repeatable), `--features`, a
# test name filter, `-- <test binary args>`. There is no workspace-wide default.
# Tests run against the live local database, so SQLX_OFFLINE is unset.
# Test Rust packages: `just rust-test -p <package> [<filter>] [-- --ignored]`.
rust-test +ARGS:
    env -u SQLX_OFFLINE CARGO_TERM_COLOR=always mj --name rust-test --cpus 8 --mem 16G --io 0 --placement local-only -- cargo test "$@"

# The same with cargo-nextest, CI's runner (profiles and per-test timeouts in
# .config/nextest.toml); arguments go to `cargo nextest run`.
# Test Rust packages with nextest: `just rust-nextest -p <package> [<filter>]`.
rust-nextest +ARGS:
    env -u SQLX_OFFLINE CARGO_TERM_COLOR=always mj --name rust-nextest --cpus 16 --mem 32G --io 1 --placement local-only -- cargo nextest run "$@"

# This can be used in any crate that uses macrodb under the hood
[no-cd]
prepare_db:
    just sqlx::prepare_db {{ DATABASE_URL }}

# Format Rust code; arguments go to `cargo fmt` (e.g. `just format --check`).
format *ARGS:
    SQLX_OFFLINE=true cargo fmt "$@"

# Regenerate dependency-unification metadata after changing any Cargo.toml:
# the workspace-hack crate (feature unification, see .config/hakari.toml) and
# the per-artifact dep closure map consumed by the flake's deploy builds.
# Runs the lock-pinned generator in tooling/xtask/, so local runs always match CI.
# CI fails if either artifact is stale; `just hakari --check` checks without writing.
hakari *ARGS:
    cargo run -p xtask -- deps "$@"

# Run a repository xtask command (the `cargo x` alias), e.g. `just x workflows`.
x *ARGS:
    cargo run -p xtask -- "$@"

clean:
    cargo clean
    git restore target/lambda

# With no arguments builds the workspace's default members; uses the SQLx cache.
# Build Rust: `just build -p <package> [--bin <name>]`.
build *ARGS:
    SQLX_OFFLINE="${SQLX_OFFLINE:-true}" mj --name cargo-build --cpus 32 --mem 64G --io 2 --placement any -- cargo build "$@"

# The end-to-end email suite (crates/testing/email_e2e/AGENTS.md): the real
# email_service, its workers and calendar_service against the provider emulators. Needs
# EMAIL_E2E_SQS_URL (ElasticMQ) and EMAIL_E2E_KAFKA_BROKERS besides Postgres
# and Redis, and for building document_storage_service either the
# repository's `bun install` or CODE_MODE_ASSETS_DIR. Arguments go to
# nextest, e.g. `just email-e2e gmail::` or `just email-e2e --stress-count 20`.
email-e2e *args:
    bash docker/imap-lab/start.sh
    SQLX_OFFLINE=true mj --name email-e2e-build --cpus 32 --mem 64G --io 2 --placement any -- cargo build -p email_service --bin email_service --bin pubsub_workers -p email_scheduled_handler --bin email_scheduled_handler -p user_link_cleanup_handler --bin user_link_cleanup_handler -p email_sfs_delete_handler --bin email_sfs_delete_handler -p email_suppression_handler --bin email_suppression_handler -p email_refresh_handler --bin email_refresh_handler -p calendar_service --bin calendar_service -p document_storage_service --bin document_storage_service -p email_focus_worker --bin email_focus_worker -p search_processing_service --bin search_processing_service --features search_processing_service/no_pdf
    SQLX_OFFLINE=true mj --name email-e2e-nextest --cpus 16 --mem 32G --io 1 --placement local-only -- cargo nextest run -P email-e2e -p email_e2e {{ args }}

# The scenarios kept for known, unfixed bugs (`#[ignore = "known bug: <class id>"]`):
# which still fail, and which now pass and should start gating.
email-e2e-known-bugs *args:
    SQLX_OFFLINE=true mj --name email-e2e-known-bugs-build --cpus 32 --mem 64G --io 2 --placement any -- cargo build -p email_service --bin email_service --bin pubsub_workers -p email_scheduled_handler --bin email_scheduled_handler -p user_link_cleanup_handler --bin user_link_cleanup_handler -p email_sfs_delete_handler --bin email_sfs_delete_handler -p email_suppression_handler --bin email_suppression_handler -p email_refresh_handler --bin email_refresh_handler -p calendar_service --bin calendar_service -p document_storage_service --bin document_storage_service -p email_focus_worker --bin email_focus_worker -p search_processing_service --bin search_processing_service --features search_processing_service/no_pdf
    SQLX_OFFLINE=true crates/testing/email_e2e/scripts/known_bugs.sh {{ args }}

# The connectors suite (crates/testing/connectors_e2e/AGENTS.md): Macro's connectors on
# dev, as two test accounts. Skips without CONNECTORS_E2E_FLAGGED_API_KEY and
# CONNECTORS_E2E_UNFLAGGED_API_KEY. Arguments go to nextest, e.g.
# `just connectors-e2e pipedream` or `just connectors-e2e --run-ignored only`.
connectors-e2e *args:
    mj --name connectors-e2e --cpus 16 --mem 32G --io 1 --placement local-only -- cargo nextest run -P connectors-e2e -p connectors_e2e {{ args }}

# What the last `just email-e2e` run covers: the functions of email and the
# backend entry points, from the records its scenarios left. Writes
# target/email-e2e-coverage/index.html. `--enforce` fails on gaps, as CI does.
email-e2e-coverage *args:
    cargo run -p xtask -- email-coverage report --results target/debug/email-e2e --results target/nextest/email-e2e --out target/email-e2e-coverage {{ args }}

# The email browser suite (apps/web/tests/email-e2e): the built web app in
# Chromium against the same stack as `email-e2e`, one stack per test. Needs
# what `email-e2e` needs and the web app's `bun install`. Arguments go to
# Playwright, e.g. `just email-e2e-browser reply` or `--repeat-each 5`.
email-e2e-browser *args:
    SQLX_OFFLINE=true mj --name email-e2e-browser-build --cpus 32 --mem 64G --io 2 --placement any -- cargo build -p email_service --bin email_service --bin pubsub_workers -p email_scheduled_handler --bin email_scheduled_handler -p document_storage_service --bin document_storage_service -p email_e2e --bin email_e2e_stacks
    just apps/web/build-email-e2e
    just apps/web/test-email-e2e-browser {{ args }}

# The same suite's full-stack tier: the tests tagged `@any-stack` or
# `@full-stack` against one instance of the local stack (`just run_local`),
# through its real gateway, sign-in and proxy. Run it inside `nix develop`;
# the instance stays up afterwards (`just stop_local --instance email-e2e`).
# Arguments go to Playwright.
email-e2e-full-stack *args:
    just run_local --no-doppler --instance email-e2e --no-frontend --traces off --no-computers
    just apps/web/build-email-e2e
    just apps/web/test-email-e2e-full-stack email-e2e {{ args }}

# Exercise real inbound IMAP and outbound SMTP through the desktop and mobile web UI.
imap-e2e-browser *args:
    bash docker/imap-lab/prepare.sh
    just run_local --no-doppler --instance imap-mail --no-frontend --traces off --no-computers --env-file docker/imap-lab/browser-profile
    just apps/web/build-email-e2e
    IMAP_LAB_REQUIRED=true just apps/web/test-email-e2e-full-stack imap-mail full-stack-imap {{ args }}

# Build dev service Docker images to pre-warm the cache used by root `run_local`.
build_dev_service_images:
  docker build -f docker/Dockerfile.dev --target services_bundle -t macro-local-rust-services:dev .
  docker build -f docker/Dockerfile.search_processing_service.dev --target search_processing_service -t macro-local-search-processing-service:dev .

# Build all lambda functions
build_lambdas compiler="":
    ulimit -n 10240 && just services/docx_unzip_service/build {{compiler}}
    ulimit -n 10240 && just services/call_recording_preview_service/build {{compiler}}
    ulimit -n 10240 && just services/delete_chat_service/build {{compiler}}
    ulimit -n 10240 && just services/organization_retention_service/build {{compiler}}
    ulimit -n 10240 && just services/organization_retention_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/upload_extractor_lambda_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/upload_extractor_service/build {{compiler}}
    ulimit -n 10240 && just services/worker_trigger_service/build {{compiler}}
    ulimit -n 10240 && just services/dataloss_prevention_service/build {{compiler}}
    ulimit -n 10240 && just services/search_upload_service/build {{compiler}}
    ulimit -n 10240 && just services/document_text_extractor_service/build {{compiler}}
    ulimit -n 10240 && just services/document_upload_finalizer_service/build {{compiler}}
    ulimit -n 10240 && just services/email_suppression_service/build {{compiler}}
    ulimit -n 10240 && just services/deleted_item_poller_service/build {{compiler}}
    ulimit -n 10240 && just services/email_refresh_service/build {{compiler}}
    ulimit -n 10240 && just services/user_link_cleanup_service/build {{compiler}}
    ulimit -n 10240 && just services/notification_retention_service/build {{compiler}}
    ulimit -n 10240 && just services/email_scheduled_service/build {{compiler}}
    ulimit -n 10240 && just services/email_sfs_delete_service/build {{compiler}}
    ulimit -n 10240 && just services/image_optimizer_service/build {{compiler}}

# TESTING

# Copies over necessary .env files for sqlx tests
setup_test_envs:
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/contacts/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/delete_chat_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_sfs_delete_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/routines/scheduled_action/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/notifications/notification/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/macro_db/macro_db_client/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/email_messages/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_refresh_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/document_text_extractor_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_trigger_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/organization_retention_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/sha_cleanup_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/roles_and_permissions/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/accounts/teams/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/frecency/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/favorites/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/reminders/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/slack_integration/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/slack_import_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/accounts/user_api_key/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/search/soup/soup/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/email/email/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/system_properties/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/properties/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/search/name_search/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_scheduled_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/saved_views/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/channels/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/channels/outbound/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/documents/documents/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/folder/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/foreign_entity/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/platform/events/stream/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/github/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/project/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/referral/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/ai_chat/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/primitives/memory/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/ai_usage/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/comms/call/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access_management/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/entity_access_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/registry/entity_registry/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/registry/entity_registry_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/integrations/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/document_storage_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/projects/tasks/task_dedup/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/databases/crm/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/ai/cloud_agents/bots/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/call_recording_preview_service/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/entities/access/share_permission_db_utils/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/billing/ai_billing/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/integrations/webhook/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./crates/calendar/calendar_events/.env
    echo "DATABASE_URL={{ DATABASE_URL }}" >> ./services/email_service/.env

setup_macrodb:
    just crates/macro_db/macro_db_client/create_db
    just crates/macro_db/macro_db_client/migrate_db

initialize_dbs: setup_macrodb

# Migrate template1 so each `#[sqlx::test]` database starts with the macrodb schema:
# Postgres clones template1 for every CREATE DATABASE, which leaves the test migrator
# nothing to apply. Every database created on this server afterwards gets the schema
# too, so only run it against a Postgres dedicated to one checkout, such as CI's.
setup_test_template:
    cd crates/macro_db/macro_db_client && sqlx migrate run --database-url {{ replace(DATABASE_URL, "/macrodb", "/template1") }}
