---
pr: 5866
title: "fix(ci): publish local-stack-binaries on every main push"
date: 2026-08-24
area: "ci"
crates: []
paths:
  - ".github/workflows/push_local_stack_binaries.yml"
  - "tooling/xtask/crates/xtask_workflows/src/workflows/push_local_stack_binaries.rs"
severity: ci
source: enriched
---

# fix(ci): publish local-stack-binaries on every main push

[#5866](https://github.com/macro-inc/macro/pull/5866), merged 2026-08-24.

## Symptom

Environment bakes and agents repeatedly compiled all 16 local stack binaries from source after merges whose outputs had never been published.

## Root cause

`push_local_stack_binaries.yml` used path filters narrower than the Nix source inputs, missing changes such as Rust under `tooling/` and root Markdown files.

## Fix

The workflow generator and `push_local_stack_binaries.yml` remove the path filter for pushes to `main`. Cache publication now runs for every main push.

## How it was found

Build logs showed successful substitution of dependencies but missing top-level outputs. Workflow history showed that publication did not run for the triggering merges.

## Prevention

No new regression test added.

## Prior art

- [#5810](https://github.com/macro-inc/macro/pull/5810): Earlier expansion of the same cache publish path filter.
