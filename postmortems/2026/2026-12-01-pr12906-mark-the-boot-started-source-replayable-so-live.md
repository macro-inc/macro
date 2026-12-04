---
pr: 12906
title: "fix(muppet): mark the boot started source replayable so live runtime updates work (P0 for rollout)"
date: 2026-12-01
area: "muppet"
crates:
  - "muppet"
paths:
  - "packages/muppet/utilities/boot/index.ts"
  - "packages/muppet/utilities/boot/test/boot.test.ts"
severity: user-facing
source: backfilled
---

# fix(muppet): mark the boot started source replayable so live runtime updates work (P0 for rollout)

[#12906](https://github.com/macro-inc/macro/pull/12906), merged 2026-12-01.

## Symptom

_not recorded_

## Root cause

**P0 for the teammate runtime rollout.** Since the boot utility was added, no running teammate can take a live runtime update.

`packages/muppet/utilities/boot/index.ts` creates the `started` source with no delivery class. `serve()` marks a behavior eligible for service-only updates only if every source it handles has a delivery class (`core/behavior.ts`: `control.eligible(started.every(({ source }) => source.delivery !== undefined))`). The teammate's lifecycle and later handlers subscribe to `started`, so the agent is never eligible and never writes `receipts/ready`.

The guest updater needs that receipt, so it refuses every update with `baseline has no matching chat readiness receipt`. This happens on Docker and Firecracker computers alike.

A live rollout on a local Docker stack showed it: release 0.2.0 was refused three times. With this one-line fix in the runtime, the next release was applied in 18 s:
- fenced, restarted and ready;
- `runtime_version` updated;
- the new runtime wrote its own ready receipt.

## Fix

- `started` is now `source(started(), 'replayable')`, with a comment explaining why. It fires once per process, and a service restart starts a new process that fires it again, so replaying it is the intended behavior.
- A test pins the delivery class. It fails without the fix.

## How it was found

_not recorded_

## Prevention

Tests changed in the fix:

- `packages/muppet/utilities/boot/test/boot.test.ts`

## Prior art

_not recorded_
