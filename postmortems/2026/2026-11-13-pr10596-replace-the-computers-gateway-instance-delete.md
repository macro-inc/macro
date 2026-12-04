---
pr: 10596
title: "fix(infra): replace the computers gateway instance delete-first"
date: 2026-11-13
area: "infra"
crates: []
paths:
  - "infra/stacks/computers-dev-gateway/index.ts"
severity: internal
source: enriched
---

# fix(infra): replace the computers gateway instance delete-first

[#10596](https://github.com/macro-inc/macro/pull/10596), merged 2026-11-13.

## Symptom

Replacing the computers gateway instance required manual deletion before a new instance could attach the existing interface.

## Root cause

Pulumi tried to create the replacement before deleting the instance that still owned the primary network interface. Preview also reported changes for read-back fields.

## Fix

`infra/stacks/computers-dev-gateway/index.ts` sets `deleteBeforeReplace` for the instance. It also ignores `sourceDestCheck` and `rootBlockDevice.tags` drift.

## How it was found

The gateway replacement for #10591 required a manual targeted delete.

## Prevention

No new regression test added.

## Prior art

None found.
