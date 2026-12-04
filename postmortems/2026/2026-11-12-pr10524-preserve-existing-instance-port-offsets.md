---
pr: 10524
title: "fix(local): preserve existing instance port offsets"
date: 2026-11-12
area: "local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_ports/src/layout.rs"
  - "tooling/xtask/crates/xtask_ports/src/layout/test.rs"
severity: internal
source: backfilled
---

# fix(local): preserve existing instance port offsets

[#10524](https://github.com/macro-inc/macro/pull/10524), merged 2026-11-12.

## Symptom

_not recorded_

## Root cause

Adding the computer gateway before an existing port shifted that port's named-instance offset, changing the address used by existing local stacks.

## Fix

- Append the computer gateway after the existing port assignments.
- Preserve the established vault offset and pin the gateway's appended offset and fixed port.

## How it was found

_not recorded_

## Prevention

_not recorded_

## Prior art

_not recorded_
