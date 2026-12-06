---
pr: 7620
title: "fix(slack): use doppler for env vars"
date: 2026-10-06
area: "slack"
crates: []
paths:
  - "infra/stacks/cloud-storage-service/index.ts"
  - "infra/stacks/cloud-storage-service/slack-import-worker.ts"
severity: internal
source: enriched
---

# fix(slack): use doppler for env vars

[#7620](https://github.com/macro-inc/macro/pull/7620), merged 2026-10-06.

## Symptom

_not recorded_

## Root cause

_not recorded_

## Fix

`infra/stacks/cloud-storage-service/slack-import-worker.ts` uses `DopplerEcsEnvironment` for the worker's container secrets and execution role. `index.ts` removes the individually wired service arguments and the unused stack reference.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
