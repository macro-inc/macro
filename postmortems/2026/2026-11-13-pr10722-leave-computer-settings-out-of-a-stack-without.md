---
pr: 10722
title: "fix(local): leave computer settings out of a stack without computers"
date: 2026-11-13
area: "local"
crates: []
paths:
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose.rs"
  - "tooling/xtask/crates/xtask_local/src/local/gen_compose/test.rs"
severity: internal
source: enriched
---

# fix(local): leave computer settings out of a stack without computers

[#10722](https://github.com/macro-inc/macro/pull/10722), merged 2026-11-13.

## Symptom

Local stacks started with `--no-computers` could leave the agent harness in a crash loop.

## Root cause

The generator set `COMPUTERS_FLEET=disabled`, which the harness rejected as an invalid selector.

## Fix

In `xtask_local/src/local/gen_compose.rs`, remove all `COMPUTERS_*` environment settings when no fleet is selected. Absence is the supported configuration.

## How it was found

_not recorded_

## Prevention

`local/gen_compose/test.rs` seeds stale computer settings and verifies that the no-fleet stack omits them.

## Prior art

None found.
