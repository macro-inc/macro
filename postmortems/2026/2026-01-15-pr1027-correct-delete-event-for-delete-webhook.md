---
pr: 1027
title: "fix(fusionauth): correct delete event for delete webhook"
date: 2026-01-15
area: "fusionauth"
crates: []
paths:
  - "infra/stacks/fusionauth-instance/index.ts"
severity: internal
source: enriched
---

# fix(fusionauth): correct delete event for delete webhook

[#1027](https://github.com/macro-inc/macro/pull/1027), merged 2026-01-15.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

Change the delete webhook subscription in `infra/stacks/fusionauth-instance/index.ts` from `userDelete` to `userDeleteComplete`. The webhook now listens for deletion completion.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
