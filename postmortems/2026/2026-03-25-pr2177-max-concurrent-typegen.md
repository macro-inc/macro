---
pr: 2177
title: "fix(ci): Max concurrent typegen"
date: 2026-03-25
area: "ci"
crates: []
paths:
  - "js/app/scripts/generate-api-schema.ts"
severity: ci
source: enriched
---

# fix(ci): Max concurrent typegen

[#2177](https://github.com/macro-inc/macro/pull/2177), merged 2026-03-25.

## Symptom

The CI API type generation job could get stuck.

## Root cause

_not recorded_

## Fix

`buildOpenApiBinaries` in `generate-api-schema.ts` builds sequential batches of up to six service crates in check mode. It includes the extra cognition models binary in the batch for that service.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
