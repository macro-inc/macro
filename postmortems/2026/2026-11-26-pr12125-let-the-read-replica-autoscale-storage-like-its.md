---
pr: 12125
title: "fix(macrodb): let the read replica autoscale storage like its primary"
date: 2026-11-26
area: "macrodb"
crates: []
paths:
  - "infra/stacks/macrodb/index.ts"
severity: internal
source: enriched
---

# fix(macrodb): let the read replica autoscale storage like its primary

[#12125](https://github.com/macro-inc/macro/pull/12125), merged 2026-11-26.

## Symptom

The production database read replica could not autoscale its storage when it approached its allocated capacity.

## Root cause

The read replica had no `MaxAllocatedStorage` ceiling. Storage autoscaling applies to each database instance independently.

## Fix

In `infra/stacks/macrodb/index.ts`, the read replica receives the same configured ceiling as the primary. That gives the replica its own storage autoscaling limit.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
