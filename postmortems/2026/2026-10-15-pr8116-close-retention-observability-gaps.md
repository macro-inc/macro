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
source: enriched
---

# fix(notifications): close retention observability gaps

[#8116](https://github.com/macro-inc/macro/pull/8116), merged 2026-10-15.

## Symptom

The notification retention canary logged trace export failures, and notification consumers had no native consumer-group lag signal.

## Root cause

The Lambda targeted a collector that was absent and could freeze before exporting spans. The Kafka consumers deliberately skipped durable group offsets.

## Fix

`macro_entrypoint` and the retention stack add a bounded flush and extension-backed trace export. `kafka_util` exposes consumer statistics, and notification consumer health reports backlog from broker and application positions.

## How it was found

The initial development retention canary emitted errors for its localhost trace exporter.

## Prevention

Tests in `kafka_util/src/statistics/test.rs`, the notification consumer `health/test.rs`, and the retention stack cover the new telemetry paths.

## Prior art

- [#8083](https://github.com/macro-inc/macro/pull/8083): Retention rollout that exposed the telemetry gaps.
