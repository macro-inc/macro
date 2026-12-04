---
pr: 8684
title: "fix(macrodb): bound dev replica connections and add memory"
date: 2026-10-26
area: "macrodb"
crates:
  - "document_storage_service"
paths:
  - "docs/development/infrastructure.md"
  - "infra/stacks/macrodb/Pulumi.dev.yaml"
  - "services/document_storage_service/AGENTS.md"
  - "services/document_storage_service/src/server.rs"
severity: user-facing
source: backfilled
---

# fix(macrodb): bound dev replica connections and add memory

[#8684](https://github.com/macro-inc/macro/pull/8684), merged 2026-10-26.

## Symptom

_not recorded_

## Root cause

The dev read replica repeatedly ran out of memory and killed PostgreSQL backends, disconnecting channel-list and other reads. It has 4 GiB of RAM, while each DSS task can open 100 replica connections and dev autoscaling permits three tasks.

## Fix

- Increase only the dev replica to `db.t4g.large` (8 GiB), matching the dev primary.
- Give the dev DSS readonly pool its own 2–20 connection limits. Excess reads wait for a pool connection instead of adding more active database work. Primary, local, and production limits retain their current values.
- Log the selected readonly limits and document the aggregate connection budget and manual resize requirement.

The steady maximum becomes 60 DSS replica connections. After every task adopts the cap, a full rolling overlap allows 120. During the first rollout, three old tasks can retain 300 connections while three new tasks add 60. Apply the replica resize before the service rollout and verify that old tasks drain.

The `macrodb` stack is deployed manually; merging this PR alone does not resize RDS. Its dev `applyImmediately` setting means the resize interrupts replica connections. No deployment has been performed. The [dev preview](https://app.pulumi.com/macro-inc/macrodb/dev/previews/dfbf5717-25ef-460f-b7ef-c068575c71d1) changes only the replica instance class.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
