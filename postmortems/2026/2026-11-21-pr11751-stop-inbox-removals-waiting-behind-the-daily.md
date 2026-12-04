---
pr: 11751
title: "fix(email): stop inbox removals waiting behind the daily removal sweep"
date: 2026-11-21
area: "email"
crates:
  - "authentication_service"
  - "email_e2e"
  - "email_refresh_handler"
  - "email_service"
  - "macro_queues"
  - "models_email"
  - "sqs_client"
  - "sqs_worker"
paths:
  - "crates/email_e2e/AGENTS.md"
  - "crates/email_e2e/coverage/entrypoints.tsv"
  - "crates/email_e2e/coverage/sources.toml"
  - "crates/email_e2e/src/infra/sqs.rs"
  - "crates/email_e2e/src/stack.rs"
  - "crates/email_e2e/tests/maintenance.rs"
  - "crates/macro_queues/src/lib.rs"
  - "crates/models_email/src/email/service/pubsub.rs"
  - "crates/models_email/src/email/service/pubsub/test.rs"
  - "crates/sqs_client/src/email.rs"
  - "crates/sqs_client/src/email/test.rs"
  - "crates/sqs_client/src/lib.rs"
  - "crates/sqs_worker/src/lib.rs"
  - "crates/sqs_worker/src/receive_messages.rs"
  - "crates/sqs_worker/src/receive_messages/test.rs"
  - "docker/docker-compose.local-e2e.yml"
  - "docs/architecture/email-backend.md"
  - "docs/runbooks/queues.md"
  - "infra/stacks/email-service/AGENTS.md"
  - "infra/stacks/email-service/index.ts"
  - "infra/stacks/monitoring/monitors/queues.ts"
  - "infra/stacks/monitoring/routing.test.ts"
  - "services/authentication_service/src/api/webhooks/user/delete_user_webhook.rs"
  - "services/email_refresh_handler/AGENTS.md"
  - "services/email_refresh_handler/src/main.rs"
  - "services/email_refresh_handler/src/outbound/sqs.rs"
  - "services/email_service/AGENTS.md"
  - "services/email_service/src/bin/pubsub_workers/pubsub_workers.rs"
  - "services/email_service/src/outbound/email_api/token_source.rs"
  - "services/email_service/src/outbound/inbox_health.rs"
  - "services/email_service/src/outbound/inbox_lifecycle.rs"
  - "services/email_service/src/outbound/user_deletion.rs"
  - "services/email_service/src/pubsub/link_manager/process.rs"
  - "services/email_service/src/pubsub/link_manager/worker.rs"
  - "services/email_service/src/pubsub/link_manager/worker/test.rs"
  - "services/email_service/src/server.rs"
  - "tooling/just/local_stack.just"
  - "tooling/xtask/crates/xtask_local/src/local/resources.rs"
  - "tooling/xtask/crates/xtask_local/src/local/resources/test.rs"
severity: user-facing
source: enriched
---

# fix(email): stop inbox removals waiting behind the daily removal sweep

[#11751](https://github.com/macro-inc/macro/pull/11751), merged 2026-11-21.

## Symptom

Inbox removal and subsequent reconnection could be delayed behind scheduled maintenance work.

## Root cause

One link-manager consumer per task handled both user requests and background watch, health, and inactive-mailbox work. A purge occupied the consumer for its whole delivery.

## Fix

The email service routes maintenance through a separate `link-maintenance` queue and keeps user-triggered operations on the link-manager path. The local stack and integration coverage include both queues.

## How it was found

_not recorded_

## Prevention

`crates/email_e2e/tests/maintenance.rs` and `services/email_service/src/pubsub/link_manager/worker/test.rs` cover maintenance routing and handling.

## Prior art

- [#8410](https://github.com/macro-inc/macro/pull/8410): addressed pacing and concurrent mailbox purges in the same background flow.
