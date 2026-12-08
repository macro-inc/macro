---
pr: 6931
title: "fix(notification): speed up read updates and reconcile stale state"
date: 2026-09-24
area: "notification"
crates:
  - "notification"
  - "web"
paths:
  - ".sqlx/query-11aa415053064f569057bd100e3aa8686566813f38bd7e90d8d076b3cc5a8b94.json"
  - ".sqlx/query-239ca21de9709a5c5e1876863d9d6f1ebd4a1e3b229d3901297a0b8af47ea65b.json"
  - ".sqlx/query-d164a8fc7b761c64c8da24a9cdbae3c5a8a716f2f391656ac0b0aef4b12e78b8.json"
  - "apps/web/src/lib/queries/notification/entity-mutations.ts"
  - "apps/web/src/lib/queries/notification/graphql/user-notifications.ts"
  - "apps/web/src/lib/queries/notification/revalidation.ts"
  - "apps/web/src/lib/queries/notification/tests/graphql-revalidation.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-notification-revalidation.test.ts"
  - "apps/web/src/lib/service-clients/service-storage/graphql-update-notifications.ts"
  - "crates/notification/src/domain/models/request.rs"
  - "crates/notification/src/domain/ports.rs"
  - "crates/notification/src/domain/service/device/test.rs"
  - "crates/notification/src/domain/service/ingress.rs"
  - "crates/notification/src/domain/service/push_notification_event/test.rs"
  - "crates/notification/src/domain/service/test.rs"
  - "crates/notification/src/domain/service/test/status_updates.rs"
  - "crates/notification/src/domain/service/voip/test.rs"
  - "crates/notification/src/outbound/queue.rs"
  - "crates/notification/src/outbound/queue/test.rs"
  - "crates/notification/src/outbound/repository.rs"
  - "crates/notification/src/outbound/repository/test.rs"
  - "crates/notification/src/outbound/repository/test/state.rs"
  - "docs/AGENT_GUIDE/channels.md"
  - "tooling/notification_sandbox/src/adapters/sandbox_repository.rs"
severity: user-facing
source: enriched
---

# fix(notification): speed up read updates and reconcile stale state

[#6931](https://github.com/macro-inc/macro/pull/6931), merged 2026-09-24.

## Symptom

Marking notifications read could leave stale unread state in mounted notification and unified list views when the response was empty or partial.

## Root cause

The mutation returned changed rows, while the client mainly revalidated channel lists. The repository could also rewrite rows that needed no status or timestamp change, and shared push keys could be cleared repeatedly.

## Fix

The notification repository filters entity updates by the requested transition and missing view time. `ingress.rs` deduplicates push clears and bounds publication concurrency. The frontend revalidates mounted readers while retaining the exact returned IDs for undo.

## How it was found

_not recorded_

## Prevention

`apps/web/src/lib/queries/notification/tests/graphql-revalidation.test.ts` covers mounted reader reconciliation. `crates/notification/src/domain/service/test/status_updates.rs` and `crates/notification/src/outbound/repository/test/state.rs` update notification state coverage.

## Prior art

- [#5741](https://github.com/macro-inc/macro/pull/5741): Earlier entity-level read and done endpoints.
