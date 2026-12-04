---
pr: 9608
title: "fix(monitoring): size the RDS freeable memory floor for small instances"
date: 2026-11-05
area: "monitoring"
crates: []
paths:
  - "infra/stacks/monitoring/AGENTS.md"
  - "infra/stacks/monitoring/README.md"
  - "infra/stacks/monitoring/monitors/rds.ts"
severity: internal
source: backfilled
---

# fix(monitoring): size the RDS freeable memory floor for small instances

[#9608](https://github.com/macro-inc/macro/pull/9608), merged 2026-11-05.

## Symptom

_not recorded_

## Root cause

Datadog monitor 16918778, "Low freeable memory for {{database_instance.name}}", applies one fixed 2 GB threshold to every prod RDS instance. `macro-connect-prod-db` is a `db.t4g.small` with 2 GiB of RAM in total. It normally keeps about 1.1 GB freeable, with about one connection, 11% CPU and no swap. So it sits permanently in alert while healthy.

Two weeks of Datadog data for the instances this monitor covers (`aws.rds.freeable_memory`, grouped by `database_instance`):

| Instance | Class | Min freeable | Max swap |
| --- | --- | --- | --- |
| macro-connect-prod-db | db.t4g.small (2 GiB) | 1.08 GB | 0 |
| fusionauthdb-prod | db.t4g.large (8 GiB) | 4.9 GB | 3.6 MB |
| macro-db-prod | db.m9g.8xlarge (was 2xlarge) | 0.35 GB (during an overload) | 10.7 GB |
| macro-db-prod-read-replica | db.m9g.2xlarge | 0.32 GB (during an overload) | 2.9 GB |

## Fix

A percentage-of-instance-memory alert would be the ideal shape, but there's nothing to divide by. CloudWatch publishes no total-memory metric, and `aws.rds.memory.total` (Enhanced Monitoring) has no data for any of these instances. A per-class split would mean a new monitor scoped by wildcard tag negation, which can't be validated without deploying. So the monitor keeps its scope and grouping, and its floor moves below the normal minimum of the smallest instance:

```
before: avg(last_1h):avg:aws.rds.freeable_memory{environment:prod OR database_instance:macro-db-prod.ctkwyjgndnfr.us-east-1.rds.amazonaws.com} by {database_instance} < 2000000000
        critical 2000000000, warning 3000000000

after:  avg(last_1h):avg:aws.rds.freeable_memory{environment:prod OR database_instance:macro-db-prod.ctkwyjgndnfr.us-east-1.rds.amazonaws.com} by {database_instance} < 250000000
        critical 250000000, warning 500000000
```

At 500 MB, a healthy 2 GiB instance has lost more than half its normal freeable memory, and an 8 GiB instance is at about 6% of its RAM. Both mean real memory pressure.

macro-db-prod coverage stays meaningful. Its own live monitors in `monitors/macrodb.ts` already watch it at baseline-tuned thresholds over 15 minutes, with Grafana copies in `prod-alerts.nix` that page:

- freeable memory: critical below 1 GB, warning below 2 GB
- replica freeable memory: critical below 750 MB, warning below 1.5 GB
- swap: critical above 5 GB, warning above 2 GB

Those cover what the old 2 GB floor caught. This monitor remains a one-hour backstop: the overloads above would still cross its 500 MB warning.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
