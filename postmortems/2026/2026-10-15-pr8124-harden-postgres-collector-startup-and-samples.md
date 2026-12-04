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
source: backfilled
---

# fix(observability): harden postgres collector startup and samples

[#8124](https://github.com/macro-inc/macro/pull/8124), merged 2026-10-15.

## Symptom

_not recorded_

## Root cause

The dev collector failed to start because Alloy could not round-trip libpq connection options. Older RDS extension views also blocked PostgreSQL 18 query statistics, and idle sessions produced activity timestamps that Loki rejected.

## Fix

- Use the monitoring role’s existing read-only and timeout defaults while preserving TLS certificate verification.
- Update pg_stat_statements views within bounded lock and statement timeouts, without resetting statistics.
- Timestamp sampled activity at collection time while preserving the original timing fields in each record.
- Document compatibility checks and the meaning of sample timestamps.
- Pin the reviewed private collector AMI `ami-0f1627b24df2d9329` in Virginia (image SHA256 `2ca90d6f920f33d8f5e427eeda29e3cdf473d200e4b2386b14754605dc789c67`); preserve the existing WAL volume during replacement.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
