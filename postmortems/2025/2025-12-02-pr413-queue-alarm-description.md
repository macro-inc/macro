---
pr: 413
title: "fix(iac): queue alarm description"
date: 2025-12-02
area: "iac"
crates: []
paths:
  - "infra/packages/resources/src/resources/queue_alarms.ts"
severity: internal
source: enriched
---

# fix(iac): queue alarm description

[#413](https://github.com/macro-inc/macro/pull/413), merged 2025-12-02.

## Symptom

The queue age alarm description showed an incorrect queue name.

## Root cause

`QueueAlarms` in `queue_alarms.ts` inserted `queue.name` into a plain template literal that did not resolve the Pulumi output.

## Fix

Changed `alarmDescription` to use `pulumi.interpolate`. Pulumi resolves the queue name when composing the description.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

- [#383](https://github.com/macro-inc/macro/pull/383): Added queue alarms in the same resource.
