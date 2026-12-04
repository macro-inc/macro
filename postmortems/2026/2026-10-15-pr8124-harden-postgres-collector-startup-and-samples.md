---
pr: 8124
title: "fix(observability): harden postgres collector startup and samples"
date: 2026-10-15
area: "observability"
crates: []
paths:
  - "infra/stacks/database-observability/Pulumi.dev.yaml"
  - "infra/stacks/database-observability/README.md"
  - "infra/stacks/database-observability/query-monitoring.sql"
  - "infra/stacks/observability/nixos/database-collector/bootstrap.py"
  - "infra/stacks/observability/nixos/database-collector/collector.alloy"
severity: internal
source: enriched
---

# fix(observability): harden postgres collector startup and samples

[#8124](https://github.com/macro-inc/macro/pull/8124), merged 2026-10-15.

## Symptom

The development PostgreSQL collector could fail at startup, query statistics could be unavailable, and Loki could reject idle-session samples.

## Root cause

Alloy could not round-trip libpq connection options. Older `pg_stat_statements` views lacked fields required by newer PostgreSQL exporters, and activity samples used old timestamps.

## Fix

The database observability stack relies on role defaults while retaining TLS verification. `query-monitoring.sql` updates `pg_stat_statements` under bounded timeouts. The collector uses collection time for the Loki timestamp and keeps original times in the record.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#8123](https://github.com/macro-inc/macro/pull/8123): Introduced the development query monitoring collector.
