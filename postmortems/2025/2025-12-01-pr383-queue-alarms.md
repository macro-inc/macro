---
pr: 383
title: "fix(iac): queue alarms"
date: 2025-12-01
area: "iac"
crates: []
paths:
  - "infra/packages/resources/src/resources/queue.ts"
  - "infra/packages/resources/src/resources/queue_alarms.ts"
severity: internal
source: enriched
---

# fix(iac): queue alarms

[#383](https://github.com/macro-inc/macro/pull/383), merged 2025-12-01.

## Symptom

_not recorded_

## Root cause

`Queue` and `QueueAlarms` used fixed Pulumi logical names for alarm resources across queues.

## Fix

Name each `QueueAlarms` component after its queue in `infra/packages/resources/src/resources/queue.ts`. Derive the oldest-message `MetricAlarm` name from the component name in `queue_alarms.ts`, giving each queue distinct alarm resource names.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
