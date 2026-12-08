---
pr: 8096
title: "fix(macrodb): manage dev's postgres 18 parameters and apply them to the replica"
date: 2026-10-15
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/Pulumi.dev.yaml"
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: enriched
---

# fix(macrodb): manage dev's postgres 18 parameters and apply them to the replica

[#8096](https://github.com/macro-inc/macro/pull/8096), merged 2026-10-15.

## Symptom

The development database replica reported `hot_standby_feedback` off even after applying the infrastructure change intended to enable it.

## Root cause

The development database ran PostgreSQL 18.3 while Pulumi still managed the old PostgreSQL 16 group. The replica used an AWS default group.

## Fix

Set the development engine and parameter family in `Pulumi.dev.yaml` to match the deployed database. Define the existing PostgreSQL 18 group in `index.ts` and attach primary and replica to it with the shared parameters.

## How it was found

An audit log showed the manual engine upgrade. The setting remained off after the previous stack update.

## Prevention

No new regression test added.

## Prior art

- [#7961](https://github.com/macro-inc/macro/pull/7961): Added the replica feedback parameter to the group managed at the time.
