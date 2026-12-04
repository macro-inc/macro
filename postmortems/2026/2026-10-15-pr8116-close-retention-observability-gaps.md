---
pr: 8116
title: "fix(notifications): close retention observability gaps"
date: 2026-10-15
area: "notifications"
crates:
  - "kafka_util"
  - "macro_entrypoint"
  - "notification"
  - "notification_retention_handler"
  - "notification_service"
paths:
  - "Cargo.lock"
  - "crates/kafka_util/AGENTS.md"
  - "crates/kafka_util/CLAUDE.md"
  - "crates/kafka_util/src/lib.rs"
  - "crates/kafka_util/src/statistics.rs"
  - "crates/kafka_util/src/statistics/test.rs"
  - "crates/macro_entrypoint/AGENTS.md"
  - "crates/macro_entrypoint/Cargo.toml"
  - "crates/macro_entrypoint/src/lib.rs"
  - "crates/macro_entrypoint/src/test.rs"
  - "crates/notification/AGENTS.md"
  - "crates/notification/Cargo.toml"
  - "crates/notification/src/inbound/notification_events_listener.rs"
  - "crates/notification/src/inbound/notification_events_listener/test.rs"
  - "crates/notification/src/outbound/notification_consumer.rs"
  - "crates/notification/src/outbound/notification_consumer/health.rs"
  - "crates/notification/src/outbound/notification_consumer/health/test.rs"
  - "docs/runbooks/notification-retention.md"
  - "infra/packages/resources/AGENTS.md"
  - "infra/packages/resources/CLAUDE.md"
  - "infra/packages/resources/src/index.ts"
  - "infra/packages/resources/src/resources/datadog.ts"
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/CLAUDE.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/index.ts"
  - "infra/stacks/monitoring/monitors/notification-retention.test.ts"
  - "infra/stacks/monitoring/monitors/notification-retention.ts"
  - "infra/stacks/notification-service/AGENTS.md"
  - "infra/stacks/notification-service/CLAUDE.md"
  - "infra/stacks/notification-service/retention.test.ts"
  - "infra/stacks/notification-service/retention.ts"
  - "services/notification_retention_handler/AGENTS.md"
  - "services/notification_retention_handler/CLAUDE.md"
  - "services/notification_retention_handler/src/handler.rs"
  - "services/notification_retention_handler/src/main.rs"
  - "services/notification_service/AGENTS.md"
severity: user-facing
source: backfilled
---

# fix(notifications): close retention observability gaps

[#8116](https://github.com/macro-inc/macro/pull/8116), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

The first dev retention canary deleted 10,000 expired notifications in 30
seconds, but emitted six trace-export errors against localhost:4317. The
Lambda had no collector, and short invocations could freeze before buffered
spans were exported. Native MSK consumer-group lag was also unavailable:
notification consumers intentionally broadcast from latest without joining
a durable group or committing offsets.

This closes the instrumentation gaps identified during the rollout of #8083
without changing retention or notification-delivery semantics.

## Fix

```text
retention invocation → completed spans → bounded flush → Datadog extension
                                                 logs → CloudWatch/Firehose

independent Kafka consumer → native statistics → periodic health reporter
                                                  ↓
                                          Datadog logs/alerts/dashboard
```

Consumer backlog uses broker high watermarks and application positions,
including prefetched records. A separate reporter detects stale callbacks
and disconnected partitions rather than displaying an old zero as healthy.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `infra/stacks/monitoring/monitors/notification-retention.test.ts`
- `infra/stacks/notification-service/retention.test.ts`

## Prior art

_not recorded_
