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
source: enriched
---

# fix(local): preserve existing instance port offsets

[#10524](https://github.com/macro-inc/macro/pull/10524), merged 2026-11-12.

## Symptom

Adding the computer gateway changed an existing service's port address for named local instances.

## Root cause

The new port was inserted ahead of the vault entry in the ordered port layout, shifting the named-instance offset.

## Fix

`xtask_ports/src/layout.rs` appends `ComputerGateway` after the existing assignments. The vault keeps its established offset.

## How it was found

_not recorded_

## Prevention

`tooling/xtask/crates/xtask_ports/src/layout/test.rs` pins the existing and new port assignments.

## Prior art

None found.
