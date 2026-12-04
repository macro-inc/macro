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
source: backfilled
---

# fix(email): stop inbox removals waiting behind the daily removal sweep

[#11751](https://github.com/macro-inc/macro/pull/11751), merged 2026-11-21.

## Symptom

_not recorded_

## Root cause

Removing an inbox goes through the link manager's queue, and so does everything the hourly refresh handler sends: watch refreshes, health polls, and, once a day, the removal of every unused and inactive inbox. Each task runs one link-manager consumer that handles one message at a time, and a large mailbox's purge runs inside its delivery for minutes. Every morning the sweep's removals filled all the consumers, so a person's removal, and the reconnect that is refused with `inbox_being_removed` until it finishes, waited behind them for a long time. Outside that window the hourly refresh and health-poll bursts still delayed it.

## Fix

The link manager gets two queues. The existing one keeps only what a person waits on; a new maintenance queue takes the sweep's periodic work, and each task runs one consumer per queue.

```
refresh handler (hourly) ── Refresh, HealthCheck, removal sweeps ──▶ link-maintenance queue ─▶ maintenance consumer
                                                                         ▲
lifecycle effect publisher ── purge of an unused/inactive removal ───────┘
                           ── purge of a person's or deleted account's removal ──────┐
API, auth service, token refresh ── DeleteUser, reauth notices, asked-for health checks ┴─▶ refresh queue ─▶ interactive consumer
```

`LinkManagerMessage::lane(sender)` is the one routing function. A sweep removal reaches the link manager twice: the sweep's message marks the inbox disconnecting, and the lifecycle's effect publisher then sends the removal that purges it, with the same reason. So unused and inactive removals stay on the maintenance lane by their reason, whoever sends them, and the sweep's purges never touch the interactive queue. A deleted owner's removal reads like an account deletion's, so only the sweep's first message of it moves.

| Message | Sweep sends | Anything else sends |
| --- | --- | --- |
| `Refresh` | maintenance | maintenance |
| `HealthCheck` | maintenance | interactive |
| `DeleteLink` unused / inactive | maintenance | maintenance |
| `DeleteLink` user deleted | maintenance | interactive |
| `DeleteLink` manually disabled / access revoked | interactive | interactive |
| `DeleteUser`, `NotifyReauthRequired` | interactive | interactive |

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `crates/email_e2e/tests/maintenance.rs`
- `docker/docker-compose.local-e2e.yml`
- `infra/stacks/monitoring/routing.test.ts`

## Prior art

_not recorded_
