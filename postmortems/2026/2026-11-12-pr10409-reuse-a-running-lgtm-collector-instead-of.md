---
pr: 10409
title: "fix(xtask): reuse a running lgtm collector instead of recreating it"
date: 2026-11-12
area: "xtask"
crates: []
paths:
  - "docs/development/running-locally.md"
  - "tooling/xtask/crates/xtask_local/src/local.rs"
  - "tooling/xtask/crates/xtask_local/src/local/test.rs"
severity: internal
source: enriched
---

# fix(xtask): reuse a running lgtm collector instead of recreating it

[#10409](https://github.com/macro-inc/macro/pull/10409), merged 2026-11-12.

## Symptom

Starting a local stack in another worktree could stop traces from other stacks.

## Root cause

Compose recreated the shared collector because the worktree-specific bind mount changed its config hash. Recreation dropped network attachments made by other stacks.

## Fix

In `xtask_local/src/local.rs`, reuse the running collector when Compose labels identify it as the shared service. Start the global service without recreation and keep per-stack network connections.

## How it was found

_not recorded_

## Prevention

Add collector reuse, replace, and start decision tests in `tooling/xtask/crates/xtask_local/src/local/test.rs`.

## Prior art

None found.
