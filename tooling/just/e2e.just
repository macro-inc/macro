# End-to-end suites: email (Rust and browser), IMAP, connectors, the local
# stack suites, and email rendering. Recipes run from the repository root.

set working-directory := '../..'
set positional-arguments

# The end-to-end email suite (crates/testing/email_e2e/AGENTS.md): the real
# email_service, its workers and calendar_service against the provider emulators. Needs
# EMAIL_E2E_SQS_URL (ElasticMQ) and EMAIL_E2E_KAFKA_BROKERS besides Postgres
# and Redis, and for building document_storage_service either the
# repository's `bun install` or CODE_MODE_ASSETS_DIR. Arguments go to
# nextest, e.g. `just e2e email gmail::` or `just e2e email --stress-count 20`.
[doc("The email suite: email_service and its workers against provider emulators.")]
email *args:
    bash docker/imap-lab/start.sh
    SQLX_OFFLINE=true mj --name email-e2e-build -- cargo build -p email_service --bin email_service --bin pubsub_workers -p email_scheduled_handler --bin email_scheduled_handler -p user_link_cleanup_handler --bin user_link_cleanup_handler -p email_sfs_delete_handler --bin email_sfs_delete_handler -p email_suppression_handler --bin email_suppression_handler -p email_refresh_handler --bin email_refresh_handler -p calendar_service --bin calendar_service -p document_storage_service --bin document_storage_service -p email_focus_worker --bin email_focus_worker -p search_processing_service --bin search_processing_service --features search_processing_service/no_pdf
    SQLX_OFFLINE=true mj --name email-e2e-nextest -- cargo nextest run -P email-e2e -p email_e2e {{ args }}

# The connectors suite (crates/testing/connectors_e2e/AGENTS.md): Macro's connectors on
# dev, as two test accounts. Skips without CONNECTORS_E2E_FLAGGED_API_KEY and
# CONNECTORS_E2E_UNFLAGGED_API_KEY. Arguments go to nextest, e.g.
# `just e2e connectors pipedream` or `just e2e connectors --run-ignored only`.
[doc("The connectors suite against dev, as two test accounts.")]
connectors *args:
    mj --name connectors-e2e -- cargo nextest run -P connectors-e2e -p connectors_e2e {{ args }}

# What the last `just e2e email` run covers: the functions of email and the
# backend entry points, from the records its scenarios left. Writes
# target/email-e2e-coverage/index.html. `--enforce` fails on gaps, as CI does.
[doc("Report what the last `just e2e email` run covered.")]
email-coverage *args:
    cargo run -p xtask -- email-coverage report --results target/debug/email-e2e --results target/nextest/email-e2e --out target/email-e2e-coverage {{ args }}

# The email browser suite (apps/web/tests/email-e2e): the built web app in
# Chromium against the same stack as `e2e email`, one stack per test. Needs
# what `e2e email` needs and the web app's `bun install`. Arguments go to
# Playwright, e.g. `just e2e email-browser reply` or `--repeat-each 5`.
[doc("The email browser suite: the built web app in Chromium.")]
email-browser *args:
    SQLX_OFFLINE=true mj --name email-e2e-browser-build -- cargo build -p email_service --bin email_service --bin pubsub_workers -p email_scheduled_handler --bin email_scheduled_handler -p document_storage_service --bin document_storage_service -p email_e2e --bin email_e2e_stacks
    just apps/web/build-email-e2e
    just apps/web/test-email-e2e-browser {{ args }}

# The same suite's full-stack tier: the tests tagged `@any-stack` or
# `@full-stack` against one instance of the local stack (`just run_local`),
# through its real gateway, sign-in and proxy. Run it inside `nix develop`;
# the instance stays up afterwards (`just stack stop --instance email-e2e`).
# Arguments go to Playwright.
[doc("The email browser suite against one instance of the local stack.")]
email-full-stack *args:
    just run_local --no-doppler --instance email-e2e --no-frontend --traces off --no-computers
    just apps/web/build-email-e2e
    just apps/web/test-email-e2e-full-stack email-e2e {{ args }}

# Exercise real inbound IMAP and outbound SMTP through the desktop and mobile web UI.
imap-browser *args:
    bash docker/imap-lab/prepare.sh
    just run_local --no-doppler --instance imap-mail --no-frontend --traces off --no-computers --env-file docker/imap-lab/browser-profile
    just apps/web/build-email-e2e
    IMAP_LAB_REQUIRED=true just apps/web/test-email-e2e-full-stack imap-mail full-stack-imap {{ args }}

# Start an isolated stack, seed it, and run the local Playwright suite.
local *ARGS:
  mj --name local-e2e -- tooling/scripts/run-local-e2e.sh --suite web -- "$@"

# Start and seed the same isolated stack, then run ignored Rust integration tests.
local-rust *ARGS:
  mj --name local-e2e-rust -- tooling/scripts/run-local-e2e.sh --suite rust -- "$@"

# Start and seed the stack, then open Playwright UI mode.
local-ui *ARGS:
  mj --name local-e2e-ui -- tooling/scripts/run-local-e2e.sh --suite web --ui -- "$@"

# Email rendering Node tests and Chromium fixtures (not inbox e2e).
# Add a fixture under packages/email-renderer/tests/fixtures, then
# `just e2e email-rendering-update`.
[doc("Email rendering Node tests and Chromium fixtures.")]
email-rendering:
    just apps/web/test-email-rendering

# Regenerate the email rendering visual baselines.
email-rendering-update:
    just apps/web/test-email-rendering-update
