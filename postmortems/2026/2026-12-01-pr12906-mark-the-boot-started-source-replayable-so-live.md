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
source: enriched
---

# fix(muppet): mark the boot started source replayable so live runtime updates work (P0 for rollout)

[#12906](https://github.com/macro-inc/macro/pull/12906), merged 2026-12-01.

## Symptom

A running teammate could refuse live runtime updates because its readiness receipt was
missing.

## Root cause

The boot utility registered `started` without a delivery class. The behavior was then
ineligible for service-only updates and never recorded readiness.

## Fix

`packages/muppet/utilities/boot/index.ts` declares the startup source replayable. A
restarted process can replay its one startup delivery and write the receipt the updater
requires.

## How it was found

A local Docker rollout refused the update three times with a missing matching readiness
receipt.

## Prevention

`packages/muppet/utilities/boot/test/boot.test.ts` checks the startup source's
replayable delivery class.

## Prior art

None found.
