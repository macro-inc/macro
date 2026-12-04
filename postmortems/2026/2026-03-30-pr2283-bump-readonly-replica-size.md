---
pr: 2283
title: "fix(db): Bump readonly replica size"
date: 2026-03-30
area: "db"
crates: []
paths:
  - "infra/stacks/macrodb/Pulumi.dev.yaml"
  - "infra/stacks/macrodb/Pulumi.prod.yaml"
severity: internal
source: enriched
---

# fix(db): Bump readonly replica size

[#2283](https://github.com/macro-inc/macro/pull/2283), merged 2026-03-30.

## Symptom

_not recorded_

## Root cause

The read replicas needed more memory than their configured instance sizes provided.

## Fix

Raised `read_replica_instance_size` from micro to small in `infra/stacks/macrodb/Pulumi.dev.yaml`. Raised it from small to medium in `Pulumi.prod.yaml`.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
