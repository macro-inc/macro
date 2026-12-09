---
pr: 3122
title: "fix[callkit]: remove duplicate notification service stack"
date: 2026-05-07
area: "unknown"
crates: []
paths:
  - "infra/packages/shared/src/macro_notify.ts"
  - "infra/stacks/cloud-storage-service/index.ts"
severity: internal
source: enriched
---

# fix[callkit]: remove duplicate notification service stack

[#3122](https://github.com/macro-inc/macro/pull/3122), merged 2026-05-07.

## Symptom

The cloud-storage Pulumi stack declared a duplicate notification-service stack reference for CallKit configuration.

## Root cause

`infra/stacks/cloud-storage-service/index.ts` called `getMacroNotify()` for the queue outputs, then constructed a second reference to read the APNs VoIP platform ARN.

## Fix

`infra/packages/shared/src/macro_notify.ts` exposes the VoIP ARN from the existing reference. The consumer reads the ARN and the queue outputs in the same call.

## How it was found

_not recorded_

## Prevention

No new regression test added.

## Prior art

None found.
